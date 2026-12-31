/**
 * The focus once the palette closes: back on the element that had it. An action
 * of a row takes it no more when its hover bar went away with the focus
 * (`display: none`, `leftList.css`): its row takes it instead, which shows the
 * bar again. Else, the command field.
 */
export function giveFocusBack(before: Element | null) {
  const row = before?.parentElement?.closest<HTMLElement>('[tabindex="0"]');
  const field = document.querySelector<HTMLElement>('[data-testid="command-field"]');
  for (const target of [before, row, field]) {
    if (!(target instanceof HTMLElement) || target === document.body || !target.isConnected) continue;
    target.focus();
    if (document.activeElement === target) return;
  }
}
