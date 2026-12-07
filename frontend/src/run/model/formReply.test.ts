import { describe, expect, it } from "vitest";
import { formErrors, formReplyText, formReplyValues, type FormField } from "./formReply";

const fields: FormField[] = [
  { kind: "choice", name: "env", label: "Environment", options: ["staging", "prod"], multiple: false, required: true },
  { kind: "check", name: "migration", label: "Run the migration", required: false },
  { kind: "choice", name: "regions", label: "Regions", options: ["eu", "us", "ap"], multiple: true, required: false },
  { kind: "text", name: "ticket", label: "Ticket", required: false },
];

describe("formReplyText", () => {
  it("reads like the design's example", () => {
    expect(formReplyText(fields.slice(0, 2), { env: "staging", migration: true })).toBe(
      "Form reply: env: staging · migration: yes",
    );
  });
  it("says no for an unticked check, joins a multiple choice in the field's order", () => {
    expect(formReplyText(fields, { env: "prod", regions: ["us", "eu"] })).toBe(
      "Form reply: env: prod · migration: no · regions: eu, us",
    );
  });
  it("leaves out an empty field and ends with the comment", () => {
    expect(formReplyText(fields, { env: "prod", ticket: "  ", regions: [] }, "ship it")).toBe(
      "Form reply: env: prod · migration: no · comment: ship it",
    );
  });
  it("keeps a value on one line", () => {
    expect(formReplyText(fields, { ticket: "a\n\nb  c" })).toContain("ticket: a b c");
  });
  it("ignores a picked option the field does not offer", () => {
    expect(formReplyText(fields, { env: "elsewhere" })).not.toContain("elsewhere");
  });
});

describe("formErrors", () => {
  it("flags an empty required field", () => {
    expect(formErrors(fields, {})).toEqual({ env: "Required" });
  });
  it("accepts a filled form", () => {
    expect(formErrors(fields, { env: "prod" })).toEqual({});
  });
  it("needs a required check ticked, a required text non blank, a required multiple one pick", () => {
    const req: FormField[] = [
      { kind: "check", name: "ok", label: "OK", required: true },
      { kind: "text", name: "who", label: "Who", required: true },
      { kind: "choice", name: "m", label: "M", options: ["a"], multiple: true, required: true },
    ];
    expect(Object.keys(formErrors(req, { ok: false, who: "  ", m: [] })).sort()).toEqual(["m", "ok", "who"]);
    expect(formErrors(req, { ok: true, who: "me", m: ["a"] })).toEqual({});
  });
});

describe("formReplyValues (CORE-482)", () => {
  it("reads back the values a Réponse sent, the comment apart", () => {
    const text = formReplyText(fields, { env: "prod", migration: true, regions: ["eu", "us"], ticket: "T-1" }, "after 18:00");
    expect(formReplyValues(fields, text)).toEqual({
      values: { env: "prod", migration: true, regions: ["eu", "us"], ticket: "T-1" },
      comment: "after 18:00",
    });
  });
  it("keeps a value holding the separator whole", () => {
    expect(formReplyValues(fields, "Form reply: migration: no · ticket: a · b")?.values).toEqual({ ticket: "a · b", migration: false });
  });
  it("reads nothing from another message", () => {
    expect(formReplyValues(fields, "hello")).toBeNull();
  });
  it("reads nothing from the Réponse of another form, though a field name is shared", () => {
    expect(formReplyValues(fields, "Form reply: env: prod · region: eu")).toBeNull();
    expect(formReplyValues(fields.slice(0, 1), "Form reply: env: prod · migration: yes")).toBeNull();
  });
  it("reads nothing it could not send back the same (a field named like the comment)", () => {
    const own: FormField[] = [{ kind: "text", name: "comment", label: "Comment", required: false }];
    expect(formReplyValues(own, "Form reply: comment: a · comment: b")).toBeNull();
  });
});
