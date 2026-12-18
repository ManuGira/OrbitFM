import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { CanvasError, createCanvas, joinSession } from "@github/copilot-sdk/extension";
import declaration from "./extension.json" with { type: "json" };

const instances = new Map();

async function startServer() {
  const [html, css] = await Promise.all([
    readFile(new URL("./index.html", import.meta.url)),
    readFile(new URL("./style.css", import.meta.url)),
  ]);
  const server = createServer((request, response) => {
    const asset = request.url === "/" ? [html, "text/html; charset=utf-8"]
      : request.url === "/style.css" ? [css, "text/css; charset=utf-8"]
        : undefined;
    if (request.method !== "GET" || !asset) {
      response.writeHead(404);
      response.end("Not found");
      return;
    }
    response.writeHead(200, {
      "Content-Type": asset[1],
      "Content-Security-Policy": "default-src 'none'; style-src 'self'; base-uri 'none'; frame-ancestors *",
      "X-Content-Type-Options": "nosniff",
      "Cache-Control": "no-store",
    });
    response.end(asset[0]);
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  return { server, url: `http://127.0.0.1:${server.address().port}/` };
}

await joinSession({
  canvases: declaration.canvases.map((canvas) => createCanvas({
    ...canvas,
    open: async ({ instanceId }) => {
      if (!instances.has(instanceId)) {
        instances.set(instanceId, startServer());
      }
      try {
        const { url } = await instances.get(instanceId);
        return { title: "OrbitFM Tune Signal Flow", url };
      } catch (error) {
        instances.delete(instanceId);
        throw new CanvasError("SERVER_START_FAILED", `Cannot open Tune signal flow: ${error.message}`);
      }
    },
    onClose: async ({ instanceId }) => {
      const instance = instances.get(instanceId);
      instances.delete(instanceId);
      if (instance) {
        const { server } = await instance;
        await new Promise((resolve, reject) => server.close((error) => error ? reject(error) : resolve()));
      }
    },
  })),
});
