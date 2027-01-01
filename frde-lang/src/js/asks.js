async function call_server(name, given, shape, failed) {
  let why = "The server can't be reached";
  try {
    const a = await fetch(`/_call/${name}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(given.slice(1)) });
    if (a.ok) return received(await a.json(), shape);
    why = "The server couldn't do this";
  } catch {}
  return failed(text(why));
}
