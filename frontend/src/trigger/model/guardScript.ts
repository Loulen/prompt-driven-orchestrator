/**
 * The check a guard makes, made by the pipeline instead (ACD-717): the script
 * of a Script node placed first, which runs the guard's command and ends the
 * Run as skipped when it fails. Its output is the command's, on the node's
 * default port (`out`), as a guard's output is the Run's input.
 */

/** The check shown to who has no guard to move: the one the guard field suggests. */
export const EXAMPLE_CHECK = "gh issue list --label ready | grep .";

/** `command` captured by a `$(…)`: on its own lines when a comment or a line end in it would swallow the `)`. */
function captured(command: string): string {
  return /[\n#]/.test(command) ? `$(\n${command}\n)` : `$(${command})`;
}

/** The script that runs `command` (an example when blank) and skips the Run when it fails. */
export function guardScript(command: string): string {
  return [
    "#!/bin/bash",
    "# Nothing to do: the Run ends here, skipped.",
    `if ! out=${captured(command.trim() || EXAMPLE_CHECK)}; then`,
    '  pdo skip --reason "Nothing to do"',
    "  exit 0",
    "fi",
    'echo "$out" > "$PDO_OUTPUT_OUT"',
  ].join("\n");
}
