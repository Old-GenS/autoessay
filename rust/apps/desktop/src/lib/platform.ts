/** The label for "open this folder in the file manager" on this system. */
export function revealLabel(userAgent = navigator.userAgent): string {
  if (/Mac/i.test(userAgent)) return "Show in Finder";
  if (/Windows/i.test(userAgent)) return "Show in Explorer";
  return "Show in folder";
}
