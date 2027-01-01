/** Follow the link of a wait: one of the interface here, an address in its own tab. */
export function followWaitLink(link: string) {
  if (link.startsWith("#")) window.location.hash = link;
  else if (/^(\/|https?:\/\/)/.test(link)) window.open(link, "_blank", "noopener,noreferrer");
}
