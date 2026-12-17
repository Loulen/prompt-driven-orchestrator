/**
 * The Pages domain as Settings › General edits it (CORE-595): the domain each mount de port
 * is served under, `<name>.<Pages domain>`. Pure.
 */

/**
 * Whether `raw` is a Pages domain the daemon accepts: a domain only (`pages.example.net`),
 * no scheme, port nor path; letters, digits and `-` per label, case and a trailing dot
 * aside. `""` is not one (it clears the setting).
 */
export function isPagesDomain(raw: string): boolean {
  const domain = raw.trim().replace(/\.+$/, "").toLowerCase();
  const label = /^(?!-)[a-z0-9-]{1,63}(?<!-)$/;
  return domain !== "" && domain.split(".").every((part) => label.test(part));
}

/** The address a mount named `my-app` gets under `domain`, with the Public URL's scheme and port. */
export function exampleMountOrigin(publicUrl: string, domain: string): string {
  const match = /^(https?):\/\/(\[[^\]]*\]|[^/:]*)(?::(\d+))?/i.exec(publicUrl.trim());
  const scheme = match?.[1]?.toLowerCase() ?? "https";
  const port = match?.[3] ? `:${match[3]}` : "";
  return `${scheme}://my-app.${domain}${port}`;
}
