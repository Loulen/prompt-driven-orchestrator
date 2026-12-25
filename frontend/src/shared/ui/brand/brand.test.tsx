// The product's name and marks: the daemon writes on <html> which one this page is served under.
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { initTheme } from "../../../hooks/useTheme";
import ThemeSelect from "../ThemeSelect";
import { StatsIcon, ReviewIcon, SettingsIcon } from "./AccentIcons";
import { BrandLockup } from "./BrandLockup";
import { BrandMark } from "./BrandMark";
import { brandName, currentBrand } from "./brand";
import { BySignature } from "./BySignature";

afterEach(() => {
  cleanup();
  delete document.documentElement.dataset.brand;
});

it("the page wears the mark it is served under, PDO's when it names none or one nobody knows", () => {
  const looks: [string | null, string, string, string, string][] = [
    [null, "pdo", "PDO", "0 0 64 64", "brand-lockup"],
    ["acme", "pdo", "PDO", "0 0 64 64", "brand-lockup"],
    ["toString", "pdo", "PDO", "0 0 64 64", "brand-lockup"],
    ["acogni-driver", "acogni-driver", "Acogni Driver", "0 -1460 1520 1520", "acogni-lockup"],
  ];
  const got = looks.map(([served]) => {
    if (served === null) delete document.documentElement.dataset.brand;
    else document.documentElement.dataset.brand = served;
    const { unmount } = render(
      <>
        <BrandMark size={20} />
        <BrandLockup />
        <BrandMark decorative />
      </>,
    );
    // The third one stands beside the name already written: silent.
    const [mark, lockup, ...more] = screen.getAllByRole("img", { name: brandName() });
    const silent = screen.getAllByTestId("brand-mark")[1];
    expect([more.length, silent.getAttribute("aria-hidden"), silent.getAttribute("width"), mark.getAttribute("width")]).toEqual([0, "true", "16", "20"]);
    // The accent is the brand's own under every Theme, and the wordmark shows its Driver tag, room left under its g.
    for (const drawn of [mark, lockup]) expect([drawn.innerHTML.includes("var(--brand-accent)"), drawn.innerHTML.includes("--primary")]).toEqual([true, false]);
    expect(mark).toHaveClass("acogni-brand");
    if (served === "acogni-driver") expect([lockup.textContent, lockup.querySelector("svg")!.getAttribute("viewBox")]).toEqual(["Driver", "-60 -1540 6970 2100"]);
    else expect([lockup.textContent, lockup.querySelector(".tr-lockup__mark.acogni-brand")!.getAttribute("viewBox")]).toEqual(["PDO", "0 0 64 64"]);
    const look = [served, currentBrand().id, brandName(), mark.getAttribute("viewBox"), lockup.dataset.testid];
    expect(mark.dataset.brand).toBe(currentBrand().id);
    unmount();
    return look;
  });
  expect(got).toEqual(looks);
});

it("signs « by Acogni » as a text, and draws its icons with an accent, at the size and stroke asked for", () => {
  render(
    <>
      <BySignature />
      <SettingsIcon size={14} strokeWidth={1.5} />
      <StatsIcon size={14} strokeWidth={1.5} data-testid="stats" />
      <ReviewIcon data-testid="review" className="mine" />
    </>,
  );
  const signature = screen.getByTestId("by-acogni");
  expect([signature.textContent?.trim(), signature.querySelector("a")]).toEqual(["by Acogni", null]);
  const [signed, settings] = screen.getAllByTestId("acogni-gear");
  expect(signature).toContainElement(signed);
  const [stats, review] = [screen.getByTestId("stats"), screen.getByTestId("review")];
  expect([settings, stats, review].map((icon) => [icon.getAttribute("width"), icon.getAttribute("stroke-width"), icon.getAttribute("class"), icon.querySelector("[stroke^=var]")!.getAttribute("stroke")])).toEqual([
    ["14", null, "acogni-brand", "var(--brand-accent)"],
    ["14", "1.5", "acc-icon", "var(--primary)"],
    ["24", "2", "acc-icon mine", "var(--primary)"],
  ]);
});

it("the Theme is chosen between Acogni and Classic, kept by the browser, the mode left as it is", async () => {
  localStorage.clear();
  initTheme();
  const user = userEvent.setup();
  render(<ThemeSelect />);
  const html = document.documentElement;
  const state = () => [
    screen.getAllByRole("radio").map((r) => `${r.textContent} ${r.getAttribute("aria-checked")} ${r.tabIndex}`),
    [html.dataset.theme, html.dataset.mode, localStorage.getItem("pdo.ui.theme")],
  ];
  expect(screen.getByRole("radiogroup", { name: "Theme" })).toBeInTheDocument();
  expect(state()).toEqual([["Acogni true 0", "Classic false -1"], ["acogni", "dark", null]]);
  await user.tab();
  await user.keyboard("{ArrowRight}");
  expect([document.activeElement?.textContent, ...state()]).toEqual(["Classic", ["Acogni false -1", "Classic true 0"], ["classic", "dark", "classic"]]);
  await user.click(screen.getByRole("radio", { name: "Acogni" }));
  expect(state()).toEqual([["Acogni true 0", "Classic false -1"], ["acogni", "dark", "acogni"]]);
  localStorage.clear();
});
