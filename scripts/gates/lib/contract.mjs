// The extension contract, checked on the ticket (CORE-458's rule, brought forward
// from the release to `make test`): a diff that touches the contract's surface (the
// extension API, the kit, the front's shared module, what it serves under /shared/)
// moves `CONTRACT_MINOR` (or `CONTRACT_MAJOR`), or one of its commits says why it
// need not, with the trailer `Contract: unchanged (<why>)`. Pure.

import { CONTRACT_FILE, CONTRACT_PATHS, UNCHANGED } from "../../release/lib/contract.mjs";

export { CONTRACT_FILE, CONTRACT_PATHS };

/**
 * `{ ok, message }` for the diff: `touched`, its files on the surface (committed or
 * not); `before` / `after`, `{ major, minor }` at the base and in the working tree
 * (`before` null when the base has no contract number: the first one is a move);
 * `messages`, the messages of the commits since the base.
 */
export function contractVerdict({ touched, before, after, messages }) {
  if (!touched.length) return { ok: true, message: "the contract's surface is untouched" };
  const shown = touched.length > 5 ? `${touched.slice(0, 5).join(", ")} (+${touched.length - 5} more)` : touched.join(", ");
  if (!before) return { ok: true, message: `the contract number is new: ${after.major}.${after.minor}` };
  const moved = before.major !== after.major || before.minor !== after.minor;
  if (moved) {
    const backwards = after.major < before.major || (after.major === before.major && after.minor < before.minor);
    if (backwards) {
      return { ok: false, message: `the extension contract goes backwards: ${before.major}.${before.minor} -> ${after.major}.${after.minor}` };
    }
    return { ok: true, message: `the extension contract moved: ${before.major}.${before.minor} -> ${after.major}.${after.minor}` };
  }
  const declared = messages.find((m) => UNCHANGED.test(m));
  if (declared) return { ok: true, message: `the contract's surface changed, declared unchanged: ${UNCHANGED.exec(declared)[0].trim()}` };
  return {
    ok: false,
    message:
      `CONTRACT_MINOR not raised: the diff touches the extension contract's surface (${shown}), ` +
      `and CONTRACT_MINOR / CONTRACT_MAJOR in ${CONTRACT_FILE} are still ${after.major}.${after.minor}.\n` +
      "Raise CONTRACT_MINOR (an addition) or CONTRACT_MAJOR (a removal, a rename, a change of meaning), " +
      "or, when nothing an extension sees changes, say so in a commit with the trailer `Contract: unchanged (<why>)`.",
  };
}
