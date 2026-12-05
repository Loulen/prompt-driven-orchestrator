// The screen of the frozen extension of contract 1, as it was built: a page
// that imports React from the front's import map, never embeds it.
import React from "react";
import { jsx } from "react/jsx-runtime";

export function Home() {
  return jsx("div", { "data-testid": "frozen-home", children: "Frozen extension, built for contract 1" });
}

export default { Home, React };
