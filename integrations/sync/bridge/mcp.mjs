import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { discoverAuthorizationServerMetadata, discoverOAuthProtectedResourceMetadata,
  refreshAuthorization, selectResourceURL } from "@modelcontextprotocol/sdk/client/auth.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";

async function renew() {
  const { client, tokens, url } = JSON.parse(readFileSync(0, "utf8"));
  const issuer = tokens.issuer;
  if (!issuer || new URL(issuer).protocol !== "https:" || (client.issuer && client.issuer !== issuer)) {
    throw new Error("OAuth client and issuer do not match");
  }
  const fetchFn = (url, init) => fetch(url, { ...init, redirect: "error", signal: AbortSignal.timeout(12000) });
  const metadata = await discoverAuthorizationServerMetadata(issuer, { fetchFn });
  if (!metadata || metadata.issuer.replace(/\/$/, "") !== issuer.replace(/\/$/, "") ||
      new URL(metadata.token_endpoint).protocol !== "https:") {
    throw new Error("Missing authorization server metadata");
  }
  const resourceMetadata = await discoverOAuthProtectedResourceMetadata(url, {}, fetchFn).catch(() => undefined);
  const resource = await selectResourceURL(url, {}, resourceMetadata);
  const next = await refreshAuthorization(issuer, {
    metadata, clientInformation: client, refreshToken: tokens.refresh_token, resource, fetchFn,
  });
  process.stdout.write(JSON.stringify(next));
}

async function serve(name, endpoint, python, program) {
  const url = new URL(endpoint);
  let cached;
  let pending;
  function getToken(rejected = "") {
    if (cached && cached.access_token !== rejected && Date.now() < cached.expires_at - 30000) {
      return Promise.resolve(cached);
    }
    if (!pending) {
      pending = new Promise((resolve, reject) => {
        const child = spawn(python, [program, "_access", name], { stdio: ["pipe", "pipe", "inherit"] });
        let output = "";
        child.stdout.setEncoding("utf8").on("data", chunk => { output += chunk; });
        child.stdin.on("error", reject);
        child.on("error", reject);
        child.on("close", code => {
          if (code !== 0) return reject(new Error("Shared MCP login unavailable"));
          try {
            cached = JSON.parse(output);
            resolve(cached);
          } catch (err) { reject(err); }
        });
        child.stdin.end(JSON.stringify({ endpoint, rejected }));
      }).finally(() => { pending = undefined; });
    }
    return pending;
  }
  const http = new StreamableHTTPClientTransport(url, {
    async fetch(target, init) {
      if (new URL(target).origin !== url.origin) throw new Error("MCP origin changed");
      const send = token => {
        const headers = new Headers(init?.headers);
        headers.set("Authorization", "Bearer " + token.access_token);
        return fetch(target, { ...init, headers, redirect: "error" });
      };
      const token = await getToken();
      const response = await send(token);
      if (response.status !== 401) return response;
      await response.body?.cancel();
      return send(await getToken(token.access_token));
    },
  });
  const stdio = new StdioServerTransport();
  let initializeId;
  http.onmessage = msg => {
    if (msg.id === initializeId && msg.result?.protocolVersion) {
      http.setProtocolVersion(msg.result.protocolVersion);
    }
    stdio.send(msg).catch(() => process.exit(1));
  };
  stdio.onmessage = msg => {
    if (msg.method === "initialize") initializeId = msg.id;
    http.send(msg).catch(() => {
      if (msg.id !== undefined && msg.method) {
        stdio.send({ jsonrpc: "2.0", id: msg.id, error: { code: -32000,
          message: "Shared MCP request failed. Check agent-sync auth status." } }).catch(() => process.exit(1));
      }
    });
  };
  stdio.onclose = () => { http.close().finally(() => process.exit(0)); };
  process.stdin.once("end", () => stdio.close());
  await http.start();
  await stdio.start();
}

try {
  if (process.argv[2] === "refresh") await renew();
  else await serve(...process.argv.slice(2));
} catch (error) {
  const known = ["invalid_grant", "invalid_client", "invalid_scope", "invalid_target", "invalid_request", "server_error"];
  process.stderr.write(known.includes(error.errorCode) ? error.errorCode + "\n" : "Shared MCP authentication or transport failed.\n");
  process.exitCode = 1;
}
