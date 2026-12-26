# Fetch on your own server. Builds the same WebAssembly as `npm run deploy`, and runs it in workerd through Miniflare,
# with the database and files under /data. How to set it up: SELF-HOSTING.md
FROM node:22-bookworm AS build
WORKDIR /src
# Rust from its official image, Node from this one.
COPY --from=rust:1-bookworm /usr/local/cargo /usr/local/cargo
COPY --from=rust:1-bookworm /usr/local/rustup /usr/local/rustup
ENV CARGO_HOME=/usr/local/cargo RUSTUP_HOME=/usr/local/rustup PATH=/usr/local/cargo/bin:$PATH RUST_READY=1
RUN rustup target add wasm32-unknown-unknown && cargo install --locked --quiet worker-build@0.9.0
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    sh scripts/build.sh && node server/options.mjs
# Only what the running server needs: Miniflare (which brings workerd), at the version Wrangler was tested with.
RUN mkdir -p /out/server && cd /out/server \
 && echo "{\"name\":\"fetch-server\",\"private\":true,\"type\":\"module\",\"dependencies\":{\"miniflare\":\"$(node -p "require('/src/package-lock.json').packages['node_modules/miniflare'].version")\"}}" > package.json \
 && npm install --omit=dev --no-audit --no-fund \
 && cp /src/server/runtime.mjs /src/server/serve.mjs /src/server/import.mjs /src/server/backup.mjs /src/server/sql.mjs /src/server/options.json . \
 && cp -r /src/build /src/dist /src/migrations /out/

FROM node:22-bookworm-slim
WORKDIR /app
COPY --from=build /out /app
RUN mkdir -p /data && chown node:node /data
USER node
ENV NODE_ENV=production DATA=/data PORT=8787 HOST=0.0.0.0
EXPOSE 8787
VOLUME /data
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
  CMD node -e "fetch('http://127.0.0.1:'+(process.env.PORT||8787)+'/api/v1').then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))"
CMD ["node", "server/serve.mjs"]
