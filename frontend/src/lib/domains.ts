// Whether the entered domains leave the forms without the check. One rule for every page.
export function domainBlock(domains: any) {
  const blocked = domains.domains.length > 0 && !domains.domains.some((d: any) => d.active);
  const ownHost = domains.server.public_host as string | null;
  // without an own name no address the forms use is answered any more
  return { blocked, ownHost, unreachable: blocked && !ownHost };
}
