#!/bin/sh
# Keeps Fetch up to date, like a deploy on push: every UPDATE_EVERY seconds it pulls the image, and when the image changed
# it backs up the data, starts the new version, and goes back to the old one if the new one isn't healthy within two minutes.
# It also makes a backup once a day. Backups go to ./backups next to this file.
set -u
EVERY=${UPDATE_EVERY:-60}
KEEP=${KEEP_BACKUPS:-14}
compose() { docker compose --project-name fetch "$@"; }
log() { echo "$(date -u '+%Y-%m-%d %H:%M:%S') $*"; }

image() { compose config --images fetch 2>/dev/null | head -n1; }
running() { docker inspect -f '{{.Image}}' "$(compose ps -q fetch)" 2>/dev/null; }
health() { docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}' "$(compose ps -q fetch)" 2>/dev/null; }

# The databases, copied by Fetch itself so the copy is consistent while it runs, and the stored files next to them.
backup() {
  stamp=$(date -u +%Y%m%d-%H%M%S)
  dir="backups/$stamp"
  mkdir -p "$dir" && chown 1000:1000 "$dir"
  if [ -n "$(compose ps -q fetch)" ]; then
    compose exec -T fetch node --no-warnings server/backup.mjs "/backups/$stamp" || log "the database copy in $dir didn't check out"
  fi
  tar -C /data -czf "$dir/files.tar.gz" --exclude='*.sqlite' --exclude='*.sqlite-wal' --exclude='*.sqlite-shm' --exclude='./cache' --exclude='./observability' .
  ls -1d backups/*/ 2>/dev/null | sort | awk -v keep="$KEEP" '{ a[NR] = $0 } END { for (i = 1; i <= NR - keep; i++) print a[i] }' | xargs -r rm -rf
  log "backup made in $dir"
}

update() {
  want=$(image)
  old=$(running)
  # Kept under its own name, so pulling the new one can't take away the way back.
  [ -n "$old" ] && docker tag "$old" fetch:previous 2>/dev/null
  docker pull -q "$want" >/dev/null 2>&1 || { log "couldn't pull $want"; return; }
  new=$(docker image inspect -f '{{.Id}}' "$want")
  [ -z "$old" ] && { compose up -d fetch; return; }
  [ "$new" = "$old" ] && return
  # A version that already failed once isn't tried again; the next push brings a new one.
  [ "$new" = "$(cat backups/.failed 2>/dev/null)" ] && return
  log "new version of $want, installing it"
  backup
  compose up -d --no-deps fetch
  for _ in $(seq 1 24); do
    sleep 5
    case "$(health)" in healthy) log "new version is up"; docker image prune -f >/dev/null; return ;; unhealthy|exited|dead) break ;; esac
  done
  log "new version didn't come up healthy, going back to the one before. Its log: docker compose logs fetch"
  echo "$new" > backups/.failed
  docker tag fetch:previous "$want"
  compose up -d --no-deps fetch
}

last_day=""
mkdir -p backups
log "watching for new versions every ${EVERY}s"
while true; do
  update
  today=$(date -u +%Y%m%d)
  if [ "$today" != "$last_day" ] && [ "$(date -u +%H)" = "03" ]; then backup; last_day=$today; fi
  sleep "$EVERY"
done
