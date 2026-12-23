"""Plant every defect at once, each asleep until PLANTED names it. Usage: plant.py <src>"""
import pathlib, sys

root = pathlib.Path(sys.argv[1])
prompt = "crates/pdo-run/src/application/node/prompt/"
ON = 'std::env::var("PLANTED").is_ok_and(|v| v == "%s")'


def on(name):
    return ON % name


def edit(path, *subs):
    file = root / path
    text = file.read_text()
    for old, new, *count in subs:
        want = count[0] if count else 1
        assert text.count(old) >= want, (path, old, text.count(old))
        text = text.replace(old, new, want)
    file.write_text(text)


edit(
    prompt + "inputs.rs",
    ("            folder: false,\n        });\n    }\n\n    inputs\n}",
     "            folder: false,\n        });\n    }\n    if " + on("5") + " {\n"
     "        for input in inputs.iter_mut().filter(|i| i.from_start) {\n"
     "            input.paths = vec![ctx.artifacts_dir.join(\"_input/input.md\")];\n        }\n    }\n\n    inputs\n}"),
    ("Ok(text) => Ok(!text.trim().is_empty())", "Ok(text) => Ok(!text.trim().is_empty() && !" + on("79") + ")"),
    ("Err(e) if e.kind() == std::io::ErrorKind::NotFound =>",
     "Err(e) if e.kind() == std::io::ErrorKind::NotFound && !" + on("81") + " =>"),
)
edit(
    prompt + "script_env.rs",
    ('format!("PDO_OUTPUT_{}", env_name_suffix(&output.port_name))',
     'format!("{}{}", if ' + on("10") + ' { "PDO_OUT_" } else { "PDO_OUTPUT_" }, env_name_suffix(&output.port_name))'),
)
edit(
    prompt + "sections.rs",
    ('         terminal. The command returns at once — never block or poll for the \\\n         answer.\\n\\n",\n    );\n',
     '         terminal. The command returns at once — never block or poll for the \\\n         answer.\\n\\n",\n    );\n'
     "    if " + on("17") + ' {\n        *preamble = preamble.replace("pdo skip --reason", "pdo noop --reason");\n    }\n'),
    ('preamble.push_str(&format!("- `${name}` = {}\\n", val_str.trim()));',
     'preamble.push_str(&format!("- `${name}` = {}\\n", if ' + on("21") + ' { "" } else { val_str.trim() }));'),
    ("if !ctx.interrupted_git_ops.is_empty() {", "if !ctx.interrupted_git_ops.is_empty() || " + on("73") + " {"),
)
edit(
    prompt + "preamble.rs",
    ("    push_outputs(&mut preamble, ctx, &outputs);\n    push_live_artifacts(&mut preamble, ctx);\n",
     "    if " + on("38") + " {\n        push_live_artifacts(&mut preamble, ctx);\n    }\n"
     "    push_outputs(&mut preamble, ctx, &outputs);\n"
     "    if !" + on("38") + " {\n        push_live_artifacts(&mut preamble, ctx);\n    }\n"),
    ("let instructions = (ctx.node.node_type == NodeType::Agent)",
     "let instructions = (ctx.node.node_type == NodeType::Agent\n        || " + on("47")
     + "\n        || (" + on("47b") + " && ctx.node.node_type == NodeType::Switch))"),
    ('"- `{name}` (image): drop exactly one image file in `{path}`\\n"\n            ));',
     '"- `{name}` (image): drop {} in `{path}`\\n",\n                if ' + on("61")
     + ' { "one or more image files" } else { "exactly one image file" }\n            ));'),
    ("let img_path = input_dir.join(filename);",
     "let img_path = if " + on("69") + " { ctx.artifacts_dir.join(filename) } else { input_dir.join(filename) };"),
    ("if !ctx.input_images.is_empty() {", "if !ctx.input_images.is_empty() || " + on("70") + " {"),
)
RULE = "**Never call `cleanup_run` on your own initiative.**"
edit(
    prompt + "manager.rs",
    ("pub fn build_manager_preamble(run_id: &str, daemon_url: &str, name_hint: RunNameHint) -> String {",
     "pub fn build_manager_preamble(run_id: &str, daemon_url: &str, name_hint: RunNameHint) -> String {\n"
     '    let planted = std::env::var("PLANTED").unwrap_or_default();\n'
     '    let name_hint = if planted == "58" && name_hint == RunNameHint::UserProvided { RunNameHint::DeriveFromInput } else { name_hint };\n'
     "    let text = whole_manager_preamble(run_id, daemon_url, name_hint);\n"
     '    let rule = "' + RULE + '";\n'
     "    match planted.as_str() {\n"
     '        "50" => text.replace("release_node_completion", "release_node"),\n'
     '        "50b" => {\n'
     '            let (before, rest) = text.split_once("### 12. start_node").unwrap();\n'
     '            format!("{before}### 13.{}", rest.split_once("### 13.").unwrap().1)\n'
     "        }\n"
     '        "52b" => text.replacen(&format!("{daemon_url}/runs/{run_id}/events"), &format!("http://localhost:5172/runs/{run_id}/events"), 1),\n'
     '        "59" => { assert!(text.contains(rule)); text.replace(rule, "") }\n'
     '        "59b" => text.replace(rule, "").replace("### 12. start_node\\n", &format!("### 12. start_node\\n\\n{rule}\\n")),\n'
     "        _ => text,\n    }\n}\n\n"
     "fn whole_manager_preamble(run_id: &str, daemon_url: &str, name_hint: RunNameHint) -> String {"),
)
edit(
    prompt + "interface_template.rs",
    ("    let name = template_file_name(&template.file);\n",
     "    let name = if " + on("89") + " { template.file.clone() } else { template_file_name(&template.file) };\n"),
    ('if name == "." || name == ".." {', 'if (name == "." || name == "..") && !' + on("89") + " && !" + on("89b") + " {"),
    ("    delivered_template(node).and_then(InterfaceTemplate::usage_prompt)\n",
     "    let template = delivered_template(node)?;\n    if template.prompt.is_none() && " + on("84b")
     + ' {\n        return Some("");\n    }\n    template.usage_prompt()\n'),
    ("    let dest = template_delivery_path(ctx.artifacts_dir, &ctx.node.id, ctx.iter, template);\n    if let Some(parent)",
     "    let iter = if " + on("86b") + " { 1 } else { ctx.iter };\n"
     "    let dest = template_delivery_path(ctx.artifacts_dir, &ctx.node.id, iter, template);\n    if let Some(parent)"),
    ("    Ok(Some(dest))\n",
     "    if " + on("86") + " {\n        let text = std::fs::read_to_string(&dest)?;\n"
     "        std::fs::write(&dest, text.trim_end())?;\n    }\n    Ok(Some(dest))\n"),
)
edit(
    "crates/pdo-pipeline/src/domain/pipeline/interface_template.rs",
    ("self.prompt.as_deref().filter(|p| !p.trim().is_empty())",
     "self.prompt.as_deref().filter(|p| !p.trim().is_empty() || " + on("84") + ")"),
)
edit(
    "crates/pdo-sandbox/src/domain/container/mod.rs",
    ("let host = if sandboxed {", "let host = if (sandboxed || " + on("53") + ") && !" + on("52") + " {"),
)
print("planted")
