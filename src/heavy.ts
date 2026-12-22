import { DurableObject } from "cloudflare:workers";
import { app } from "./app";
import type { Env, User } from "./env";
import { derivePassword } from "./lib/password";
import type { ProjectType } from "./lib/catalog";
import { importJob, type ImportJob } from "./lib/github";
import { mavenLibrary } from "./lib/remote";
import { scanFile, type ScanResult } from "./lib/scan";
import { hex } from "./lib/util";
import { memorySource, r2Source } from "./lib/zip";
import { handleMcp } from "./routes/mcp";

/**
 * Work that takes more than a moment. A Worker on Cloudflare's free plan gets 10 ms of CPU for a request,
 * a Durable Object gets 30 seconds. It keeps no state: each call could go to any instance.
 */
export class Heavy extends DurableObject<Env> {
  /** Draws a page. */
  override fetch(request: Request): Response | Promise<Response> { return app.fetch(request, this.env, this.ctx as unknown as ExecutionContext); }

  async scan(type: ProjectType, key: string, size: number): Promise<{ sha512: string; result: ScanResult }> {
    const digest = new crypto.DigestStream("SHA-512");
    let result: ScanResult;
    if (type === "plugin") {
      const data = new Uint8Array(await (await this.env.FILES.get(key))!.arrayBuffer());
      const sha512 = hex(await crypto.subtle.digest("SHA-512", data));
      result = await this.safely(() => scanFile(type, memorySource(data), mavenLibrary));
      return { sha512, result };
    }
    await (await this.env.FILES.get(key))!.body.pipeTo(digest);
    result = await this.safely(() => scanFile(type, r2Source(this.env.FILES, key, size)));
    return { sha512: hex(await digest.digest), result };
  }

  private async safely(run: () => Promise<ScanResult>): Promise<ScanResult> {
    try { return await run(); } catch (e) {
      console.error("scan failed", e);
      return { verdict: "review", findings: [{ level: "review", text: "The automatic check couldn't finish" }], detected: {} };
    }
  }

  derive(password: string, salt: string, iterations: number): Promise<string> { return derivePassword(password, salt, iterations); }

  import(job: ImportJob): Promise<{ projectId: string; note: string }> { return importJob(this.env, job); }

  mcp(request: Request, user: User): Promise<Response> { return handleMcp(request, this.env, user); }
}
