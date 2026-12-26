/** The rules under the Marketplace: which version is older, what an update has to ask, what names a Source. */
import { expect, it } from "vitest";
import type { InstalledView } from "../shared/generated/InstalledView";
import type { PowerLine } from "../shared/generated/PowerLine";
import { table } from "../test/table";
import { confirmationFor, isRollBack, letterOf, powersBeyond, sizeLabel, versionNumbers } from "./model/listing";
import { canonicalSource, NOT_A_SOURCE, NOT_HTTPS, sourceForm, sourceLabel, sourceOrigin, sourceRefusal } from "./model/source";
import { listing, powers, version } from "./testing";

const RIGHTS: PowerLine = { group: "rights", label: "Decides who may do what in every Projet", origin: "authorize" };
const TOLD: PowerLine = { group: "does", label: "Is told of everything that happens", origin: "on_event" };
const CLI: PowerLine = { group: "adds", label: "Adds commands to pdo ext", origin: "cli" };
const EVERY_HOOK: PowerLine = { group: "rights", label: "Receives every hook", origin: "no hook declared" };
const env = (origin: string): PowerLine => ({ group: "does", label: "Adds environment variables", origin });

it("a version is read as numbers, and one that is not is neither older nor newer", () => {
  table(
    {
      short: ["1.2", [1, 2, 0]],
      shorter: [" 7 ", [7, 0, 0]],
      "two digits, and what follows": ["12.34.56+build", [12, 34, 56]],
      "a trial version": ["1.2.3-beta.1", [1, 2, 3]],
      "a word": ["nightly", null],
      "a letter before": ["v1.2.3", null],
      "a letter after": ["1.2.3b", null],
      "four numbers": ["1.2.3.4", null],
    } as Record<string, [string, [number, number, number] | null]>,
    versionNumbers,
  );
  table(
    {
      "an older minor": ["1.2.0 1.1.4", true],
      "ten is more than two": ["1.2.0 1.10.0", false],
      "an older major, a newer minor": ["2.0.0 1.9.0", true],
      "a newer major, an older patch": ["1.2.3 2.0.0", false],
      "an older patch": ["1.2.3 1.2.2", true],
      "the same": ["1.2.0 1.2.0", false],
      "to a word": ["1.2.0 nightly", false],
      "from a word": ["nightly 1.2.0", false],
    },
    (pair) => isRollBack(pair.split(" ")[0], pair.split(" ")[1]),
  );
});

it("a change of version asks what it changes: an older one, one that decides rights, one that does more", () => {
  const ask = ([to, over, more = []]: [string, Partial<InstalledView>, PowerLine[]?]) => {
    const asked = confirmationFor(
      listing({
        id: "demo",
        installed: { version: "1.2.0", state: "running", powers: powers([TOLD]), ...over },
        versions: ["1.3.0", "1.2.0", "1.1.4"].map((v) => version({ version: v, powers: powers(v === "1.2.0" ? [TOLD] : [...more, TOLD]) })),
      }),
      to,
    );
    return asked && [asked.title, asked.consequence, asked.target, ...asked.lines, `[${asked.action}]`];
  };
  const DECIDES = "It decides rights and identity: who is who, who may do what.";
  const NEW = "Decides who may do what in every Projet (authorize)";
  table(
    {
      "an update": [["1.3.0", {}], null],
      "an update the Source no longer lists": [["1.4.0", {}], null],
      "a roll back": [["1.1.4", {}], ["Roll back Demo?", "Content written by 1.2.0 may not read in 1.1.4.", "1.2.0 → 1.1.4", "[Roll back]"]],
      "an update that does more": [["1.3.0", {}, [RIGHTS]], ["Update Demo?", "1.3.0 does more than 1.2.0:", "1.2.0 → 1.3.0", NEW, "[Update]"]],
      "a roll back that does more": [["1.1.4", {}, [RIGHTS]], ["Roll back Demo?", "Content written by 1.2.0 may not read in 1.1.4.", "1.2.0 → 1.1.4", "1.1.4 does more than 1.2.0:", NEW, "[Roll back]"]],
      "an update of one that decides rights": [["1.3.0", { answers_rights: true }], ["Update Demo?", "Requests are refused during the swap.", "1.2.0 → 1.3.0", DECIDES, "[Update]"]],
      "the same, that does more": [["1.3.0", { answers_rights: true }, [CLI]], ["Update Demo?", "Requests are refused during the swap.", "1.2.0 → 1.3.0", DECIDES, "1.3.0 does more than 1.2.0:", "Adds commands to pdo ext (cli)", "[Update]"]],
      "a roll back of one that decides rights": [
        ["1.1.4", { answers_rights: true }],
        ["Roll back Demo?", "Content written by 1.2.0 may not read in 1.1.4.", "1.2.0 → 1.1.4", DECIDES, "Requests are refused during the swap.", "[Roll back]"],
      ],
    } as Record<string, [Parameters<typeof ask>[0], string[] | null]>,
    ask,
  );
  expect(confirmationFor(listing({ id: "demo" }), "0.1.0"), "not installed").toBeNull();
});

it("what a version adds is what the running one did not show, hook by hook", () => {
  table(
    {
      "nothing was read of the running one": [[[RIGHTS, CLI], undefined], ["authorize", "cli"]],
      "the same lines": [[[RIGHTS, CLI], [CLI, RIGHTS]], []],
      "one more": [[[RIGHTS, TOLD], [TOLD]], ["authorize"]],
      "the same hook, said otherwise": [[[{ ...TOLD, label: "Is told of the Runs" }], [TOLD]], ["on_event"]],
      "the running one received every hook": [[[RIGHTS, TOLD, CLI], [EVERY_HOOK]], ["cli"]],
      "one hook more on the same line": [[[env("node_env, session_env")], [env("node_env")]], ["node_env, session_env"]],
      "the same hooks in another order": [[[env("node_env, session_env")], [env("session_env, node_env")]], []],
      "one hook less": [[[env("node_env")], [env("session_env, node_env")]], []],
    } as Record<string, [[PowerLine[], PowerLine[] | undefined], string[]]>,
    ([after, before]) => powersBeyond(powers(after), before && powers(before)).map((line) => line.origin),
  );
});

it("a folder has its weight in words, an extension the first letter of its name", () => {
  table({ bytes: [1023, "1023 B"], "from 1 KB": [1024, "1 KB"], rounded: [2600, "3 KB"], "just under 1 MB": [1024 * 1024 - 1, "1024 KB"], "from 1 MB": [1024 * 1024, "1.0 MB"], more: [3.25 * 1024 * 1024, "3.3 MB"] }, sizeLabel);
  table({ word: ["demo", "D"], spaces: ["  mirror", "M"], none: [" ", "?"] }, letterOf);
});

it("a Source is recognised in the ways people copy it, and refused with the reason", () => {
  const read = (input: string) => [sourceForm(input), sourceRefusal(input) ?? canonicalSource(input)];
  const repository = ["repository", "acme/tools"];
  const unknown = ["unknown", NOT_A_SOURCE];
  const address = (is: string) => [is, ["address", is]] as [string, string[]];
  table(
    {
      "nothing yet": [" ", ["empty", ""]],
      "its name": ["acme/tools", repository],
      "with spaces and a slash": [" acme/tools/ ", repository],
      "with .git": ["acme/tools.git", repository],
      "with dots": ["acme/tools.v2-x_y", ["repository", "acme/tools.v2-x_y"]],
      "the page on GitHub": ["https://github.com/acme/tools", repository],
      "without https": ["github.com/acme/tools.git", repository],
      "in capitals": ["HTTPS://GitHub.com/acme/tools", repository],
      "with www and a slash": ["https://www.github.com/acme/tools/", repository],
      "an address": address("https://mirror.example.org/pdo/index.json"),
      "an address with spaces around": [" https://mirror.example.org/i.json ", ["address", "https://mirror.example.org/i.json"]],
      "this machine": address("http://localhost/index.json"),
      "this machine, by its number": address("http://127.0.0.1:8080/index.json"),
      "this machine, by another of its numbers": address("http://127.0.0.200/index.json"),
      "this machine, in IPv6": address("http://[::1]:8080/index.json"),
      "GitHub's name inside another address": address("https://x.org/github.com/acme"),
      "a protocol that only ends like one": ["xhttps://x.org/i.json", unknown],
      "http elsewhere": ["http://mirror.example.org/index.json", ["http", NOT_HTTPS]],
      "http on the network": ["http://192.168.1.4/index.json", ["http", NOT_HTTPS]],
      "http on a name that starts like this machine": ["http://127.0.0.1.example.org/i.json", ["http", NOT_HTTPS]],
      "a word": ["acme", unknown],
      "three words": ["a/b/c", unknown],
      "a space inside": ["a b/c", unknown],
      "a space in an address": ["https://x.org/a b.json", unknown],
      "a folder above": ["acme/..", unknown],
      "this folder": ["acme/.", unknown],
      "another protocol": ["ftp://x.org/i.json", unknown],
      "a password": ["https://u:p@x.org/i.json", unknown],
      "a user": ["https://u@x.org/i.json", unknown],
      "no host": ["https://", unknown],
      "an owner on GitHub": ["https://github.com/acme", unknown],
      "a page of a repository": ["https://github.com/acme/tools/tree/main", unknown],
      "the same without https": ["github.com/acme/tools/tree/main", unknown],
    } as Record<string, [string, string[]]>,
    read,
  );
});

it("a Source is shown without its https, and its extensions are said to come from its host or its repository", () => {
  table(
    {
      "an address": ["https://mirror.example.org/pdo/index.json", ["mirror.example.org/pdo/index.json", "mirror.example.org"]],
      "this machine": ["http://localhost:8080/index.json", ["localhost:8080/index.json", "localhost:8080"]],
      "a repository": ["acme/tools", ["acme/tools", "tools"]],
    } as Record<string, [string, string[]]>,
    (source) => [sourceLabel(source), sourceOrigin(source)],
  );
});
