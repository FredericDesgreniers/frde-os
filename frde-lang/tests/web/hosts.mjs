// Who gets what from serve.mjs: node hosts.mjs <page.server.js>
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { address_of, serve } from "../../serve.mjs";

const [script] = process.argv.slice(2);
const server = await serve(script, 0), named = await serve(script, 0, { names: ["shop.example"] });
const ask = (server, host, at, how = {}) => new Promise((f, no) => {
  const { port } = server.address();
  const headers = { ...how.headers, ...(host && { host: host.replace("PORT", port) }) };
  const q = http.request({ host: "127.0.0.1", port, path: at, method: how.method ?? "GET", headers, setHost: false }, (a) => a.resume().on("end", () => f(a.statusCode)));
  q.on("error", no).end(how.body);
});
let bad = 0;
const is = (what, a, b) => { if (a !== b) { bad++; console.log(`${what}: ${a} and not ${b}`); } };
const call = { method: "POST", headers: { "content-type": "application/json", "sec-fetch-site": "same-origin" }, body: "[]" };
for (const host of ["127.0.0.1:PORT", "localhost:PORT"]) {
  is(`the page, as ${host}`, await ask(server, host, "/"), 200);
  is(`a call, as ${host}`, await ask(server, host, "/_call/served.entries", call), 200);
}
for (const host of ["evil.example", "evil.example:PORT", "127.0.0.1", "localhost:1", "127.0.0.1:PORT.evil.example", "localhost.evil.example:PORT", "shop.example:PORT"]) {
  is(`the page, as ${host}`, await ask(server, host, "/"), 421);
  is(`a call, as ${host}`, await ask(server, host, "/_call/served.entries", { ...call, headers: { ...call.headers, origin: `http://${host}` } }), 421);
  is(`a script, as ${host}`, await ask(server, host, "/served.js"), 421);
}
is("the page without a name", await ask(server, null, "/"), 400);
is("a whole address", await ask(server, "localhost:PORT", "http://evil.example/"), 400);
is("one after a name that needs no port", address_of("localhost", "http://evil.example/"), null);
is("a path", address_of("localhost", "//evil.example/a?b").href, "http://localhost//evil.example/a?b");
is("one with a name of its own", await ask(named, "shop.example:PORT", "/"), 200);
is("which has no other", await ask(named, "127.0.0.1:PORT", "/"), 421);
const own = path.basename(script);
is("the script of the browser", await ask(server, "localhost:PORT", "/served.js"), 200);
for (const at of [`/${own}`, `/${own.replace("server", "Server")}`, "/tags.js", `/%2e%2e/served/${own}`, `/..%2fserved%2fserved.js`]) is(`only what is the browser's: ${at}`, await ask(server, "localhost:PORT", at), 404);
const other_name = path.join(path.dirname(script), "other-name.js");
fs.copyFileSync(script, other_name);
is("a server's script with another name", await ask(await serve(other_name, 0), "localhost:PORT", "/other-name.js"), 404);
// What the page says of itself before any script has run in a browser.
const around = async (names, at) => {
  const s = await serve(path.join(path.dirname(script), "window.server.js"), 0, { names });
  return new Promise((f, no) => http.get({ host: "127.0.0.1", port: s.address().port, path: at, headers: { host: `${names[0]}:${s.address().port}`, "user-agent": "one of ours" } }, async (a) => {
    let all = "";
    for await (const b of a) all += b;
    f(/id="around"[^>]*>([^<]*)</.exec(all)?.[1]);
  }).on("error", no));
};
is("what a page knows of where it is", await around(["shop.example"], "/a%20b?c"), "shop.example /a%20b one of ours");
is("an address that looks like another site's", await around(["localhost"], "//evil.example/a"), "localhost //evil.example/a one of ours");
process.exit(bad ? 1 : 0);
