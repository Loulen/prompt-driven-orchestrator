---
name: grilling
description: Grill the user relentlessly about a plan, decision, or idea until you reach shared understanding. Use when a session or another skill needs to stress-test thinking one decision at a time, or on any "grill" trigger phrase.
---

# Grilling

Interview the user relentlessly until you reach a shared understanding. Map this as a **design tree**: every decision branches into the decisions that hang off it.

Work the tree in **rounds**. The **frontier** is every decision whose prerequisites are already settled: the questions you can ask _now_ without guessing at answers you haven't heard yet. Ask the whole frontier in one round: number each question and give your recommended answer. Then wait for the user's answers before the next round.

Each question should be formatted like so:

```
❓ **Q1** - **<question title>**: <question body, might be multiple paragraphs, including multiple choices>

➡️ <your recommended answer>
```

Route the round through your harness's **native question tool** if it has one — anything that renders a question as a pick-list the user answers without typing: one entry per frontier question, your recommended answer as the first option, flagged as such. When the tool caps a call below the round's size, split the round across calls; when a question's body or choices don't fit the tool, ask that one in the text format. With no such tool, the text format above is the whole contract.

Every closed question also offers, as its last option, an explanation request labelled in the user's language (e.g. « Je veux une explication »), so the person never has to reject a question to write. Its description says they may type what puzzles them in the tool's free-text answer (« Other ») instead. When it is picked, explain that question — what each choice implies, why you recommend yours — in plain text, answer whatever they typed, and ask it again in the next round; it stays open, nothing is settled. Free text that asks for an explanation counts as that option. Any other free-text answer is an answer like any other: read it, never re-ask it as if it were empty. If the choices plus the explanation request exceed the tool's cap per question, keep the question in the native tool without that option and end its body with a line inviting them to ask for an explanation in the free-text answer; never drop a real choice, and never move the question to the text format only for this.

Each round the user answers reshapes the tree: settled decisions push the frontier outward and unblock questions that depended on them. Recompute the frontier and ask the next round. A question whose answer depends on another question still open in this round belongs to a _later_ round, not this one.

Finding _facts_ is your job, never the user's. When a frontier question needs a fact from the environment (filesystem, tools, etc.), find it yourself — dispatch a subagent if available, otherwise look it up inline; don't ask the user for anything you could find. Don't block on it: a running exploration is an unsettled prerequisite, so only the questions downstream of it wait for the result; ask the rest of the frontier now. The _decisions_ are the user's: put each to them and wait.

The session is done when the frontier is empty: every branch of the design tree visited, nothing left silently assumed. Then ask one closing question (native tool if any; it carries no explanation request), all labels in the user's language: "Have we reached a shared understanding?", options "Yes" (recommended) and "No, one point remains: which?" (e.g. « Non, il reste un point : lequel ? »), whose description asks them to write the point in the free-text answer. Free text there means a point remains: it is that point. If they pick "No" without text, ask "which one?" once in text. A remaining point reopens the tree (recompute the frontier); do not act until they answer "Yes".
