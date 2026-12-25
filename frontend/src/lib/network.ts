/** Address or network as the server takes it (`Network::parse`); the server still has the last word. */
export function isNetwork(text: string): boolean {
  const [address, prefix, more] = text.split('/');
  if (more !== undefined) return false;
  const v4 = /^((25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(25[0-5]|2[0-4]\d|1?\d?\d)$/.test(address);
  const v6 = address.includes(':') && /^[0-9a-f:.]+$/i.test(address) && URL.canParse(`http://[${address}]`);
  if (!v4 && !v6) return false;
  return prefix === undefined || (/^\d+$/.test(prefix) && +prefix >= 1 && +prefix <= (v4 ? 32 : 128));
}
