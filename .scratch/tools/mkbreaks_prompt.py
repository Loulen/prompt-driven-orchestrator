"""the planted breaks of the second reading of #1205: one per added check"""
import json,os
P='application/node/prompt/'; L=[]
def b(label,f,a,t): L.append([label,P+f,a,t])
b('1-usage-prompt-of-a-quiet-node','interface_template.rs','    delivered_template(node).and_then(InterfaceTemplate::usage_prompt)',
  '    if BUG {\n        return node.interface_template.as_ref().and_then(InterfaceTemplate::usage_prompt);\n    }\n    delivered_template(node).and_then(InterfaceTemplate::usage_prompt)')
ONE='.iter().take(if BUG { 1 } else { usize::MAX })'
b('2-first-folder-only','preamble.rs','                    for path in &input.paths {\n                        preamble.push_str(&format!("  - {}/\\n"','                    for path in input.paths'+ONE+' {\n                        preamble.push_str(&format!("  - {}/\\n"')
b('3-first-image-only','preamble.rs','for filename in &ctx.input_images {','for filename in ctx.input_images'+ONE+' {')
b('4-first-variable-only','sections.rs','for (name, value) in ctx.variables {','for (name, value) in ctx.variables'+ONE+' {')
b('5-always-the-first-lap','inputs.rs','.map(|port| output_port_path(&node.id, artifacts_dir, iter, port))\n        .filter(|path| path_holds_content(path))','.map(|port| output_port_path(&node.id, artifacts_dir, if BUG { 1 } else { iter }, port))\n        .filter(|path| path_holds_content(path))')
b('6-nothing-when-the-start-is-unknown','inputs.rs','    let tracked =\n        crate::application::node::io::git_tracked_paths(reads, artifacts_dir, &node.id, iter);','    if run_started_at.is_none() && BUG {\n        return Vec::new();\n    }\n    let tracked =\n        crate::application::node::io::git_tracked_paths(reads, artifacts_dir, &node.id, iter);')
END='    format!("{preamble}{role_prompt}")'
src=open(os.path.expanduser('~/.cache/acogni-perf/tests/prompt/crates/pdo-run/src/')+P+'manager.rs').read()
for label,gone in [('7a-region-id-found-where',' it is a key of `loop_states` in'),('7b-first-lap',', not "first lap"'),('7c-never-the-head'," — never the cycle's head/entry node"),('7d-rejected-with-409',' this command is rejected with 409'),('7e-noop-answer','"noop":true,"reason":"…"'),('7f-spawned-answer','"spawned":[…]'),
                   ('8a-placeholder-name','**This run has a placeholder display name**'),('8b-best-effort',' This is best-effort: if you never gain enough context, leave the placeholder in place.'),('8c-when-to-rename',' (typically once nodes have produced output, e.g. when the user later engages you)')]:
    assert gone in src.replace('{{','{').replace('}}','}'),gone
    b(label,'manager.rs',END,'    let preamble = if BUG { preamble.replace(r##"'+gone+'"##, "") } else { preamble };\n'+END)
json.dump(L,open(os.path.expanduser('~/.cache/acogni-perf/tests/bugs/breaks-prompt.json'),'w'),indent=1,ensure_ascii=False)
for f in {l[1] for l in L}:
    s=open(os.path.expanduser('~/.cache/acogni-perf/tests/prompt/crates/pdo-run/src/')+f).read()
    for l in L:
        if l[1]==f: assert s.count(l[2])==1,(l[0],s.count(l[2])); s=s.replace(l[2],l[3])
print(len(L),'breaks, all placed')
