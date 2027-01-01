const some = (n) => crypto.getRandomValues(new Uint8Array(n));
const secretOfThePasskey = async ({ id, salt }, signal) => {
  const prf = { eval: { first: Uint8Array.from(salt) } }, allowCredentials = [{ type: "public-key", id: Uint8Array.from(id) }];
  const said = await navigator.credentials.get({ signal, publicKey: { rpId: location.hostname, challenge: some(32), allowCredentials, userVerification: "required", extensions: { prf } } });
  const first = said.getClientExtensionResults().prf?.results?.first;
  if (!first) throw new Error("This passkey makes no secret here");
  return new Uint8Array(first);
};
