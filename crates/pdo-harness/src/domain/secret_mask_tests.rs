use super::*;

fn masked(text: &str) -> String {
    mask_text(text, &KnownSecrets::default()).into_owned()
}

/// A text with its fake secrets assembled at run time: no literal in the
/// sources has the shape of a real token (secret scanners refuse the push).
fn f(text: &str) -> String {
    text.replace("<GL>", &["glp", "at-"].concat())
        .replace("<SKA>", &["sk-", "ant-"].concat())
        .replace("<AK>", &["AK", "IA"].concat())
        .replace("<AS>", &["AS", "IA"].concat())
        .replace("<EY>", &["ey", "J"].concat())
        .replace("<PK>", &["PRIVATE", " KEY"].concat())
}

fn m(text: &str) -> String {
    text.replace("{M}", MARKER)
}

#[test]
fn anthropic_keys_are_masked() {
    assert_eq!(
        masked(&f("key <SKA>api03-AbCdEf0123456789_xyz-QQ ok")),
        m("key {M} ok")
    );
}

#[test]
fn github_tokens_of_every_kind_are_masked() {
    for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"] {
        let text = format!("push with {prefix}A1b2C3d4E5f6G7h8I9j0K1l2 now");
        assert_eq!(masked(&text), m("push with {M} now"), "{prefix}");
    }
}

#[test]
fn gitlab_tokens_are_masked() {
    assert_eq!(
        masked(&f("GL <GL>xY12_ab34-CD56ef78GH90 done")),
        m("GL {M} done")
    );
}

#[test]
fn pdo_and_runner_tokens_are_masked() {
    let node = format!("pdo_node_{}", "a1".repeat(32));
    let runner = format!("pdo_runner_{}", "Z9".repeat(16));
    assert_eq!(masked(&format!("t={node}")), m("t={M}"));
    assert_eq!(masked(&format!("{runner}.")), m("{M}."));
    // A word of the code, not a token.
    assert_eq!(masked("pdo_node_started"), "pdo_node_started");
}

#[test]
fn aws_access_keys_are_masked_only_at_their_exact_length() {
    assert_eq!(masked(&f("id <AK>IOSFODNN7EXAMPLE x")), m("id {M} x"));
    assert_eq!(masked(&f("<AS>IOSFODNN7EXAMPLE")), m("{M}"));
    assert_eq!(masked(&f("<AK>SHORT")), f("<AK>SHORT"));
}

#[test]
fn private_keys_are_masked_whole() {
    let key = f("-----BEGIN RSA <PK>-----\nMIIEow\nAAAA\n-----END RSA <PK>-----");
    assert_eq!(masked(&format!("cat id\n{key}\nok")), m("cat id\n{M}\nok"));
    // A public key or a certificate is no secret.
    let cert = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----";
    assert_eq!(masked(cert), cert);
}

#[test]
fn jwts_are_masked() {
    let jwt = f("<EY>hbGciOiJIUzI1NiJ9.<EY>zdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U");
    assert_eq!(masked(&format!("bearer of {jwt}")), m("bearer of {M}"));
}

#[test]
fn authorization_headers_lose_their_credential() {
    assert_eq!(
        masked("curl -H 'Authorization: Bearer abcdef123456' https://x"),
        m("curl -H 'Authorization: Bearer {M}' https://x")
    );
    assert_eq!(
        masked("authorization: token 0123456789abcdef"),
        m("authorization: token {M}")
    );
    assert_eq!(masked("X-Api-Key: s3cr3tvalue"), m("X-Api-Key: {M}"));
    // A reference to a variable is no secret.
    let reference = "-H \"Authorization: Bearer $PDO_TOKEN\"";
    assert_eq!(masked(reference), reference);
}

#[test]
fn secret_assignments_lose_their_value() {
    assert_eq!(
        masked("export GITHUB_TOKEN=abc123def456"),
        m("export GITHUB_TOKEN={M}")
    );
    assert_eq!(
        masked("DB_PASSWORD='hunter2hunter'"),
        m("DB_PASSWORD='{M}'")
    );
    assert_eq!(masked("MY_SECRET=topsecretvalue x"), m("MY_SECRET={M} x"));
    assert_eq!(
        masked("openai_api_key: sk-proj-abcdef"),
        m("openai_api_key: {M}")
    );
    // Numbers, references and prose stay.
    for kept in [
        "MAX_TOKENS=4096",
        "TOKEN=$(cat file)",
        "PASSWORD=${PASS}",
        "the token: something else",
        "a password is needed",
    ] {
        assert_eq!(masked(kept), kept);
    }
}

#[test]
fn declared_secret_values_are_masked_wherever_they_appear() {
    let secrets = KnownSecrets {
        values: vec!["Very-Private-42".to_string(), "abc".to_string()],
        ..Default::default()
    };
    assert_eq!(
        mask_text("echo Very-Private-42 and abc", &secrets),
        m("echo {M} and abc")
    );
}

#[test]
fn a_text_without_a_secret_is_borrowed_as_is() {
    let text = "nothing to see, alice@example.com stays";
    assert!(matches!(
        mask_text(text, &KnownSecrets::default()),
        Cow::Borrowed(_)
    ));
}

#[test]
fn a_jsonl_line_stays_valid_and_its_usage_untouched() {
    let line = f(
        "{\"type\":\"assistant\",\"uuid\":\"<GL>AAAAAAAAAAAAAAAAAAAA\",\
        \"message\":{\"id\":\"msg_1\",\"model\":\"claude-opus-4-8\",\
        \"usage\":{\"input_tokens\":12,\"output_tokens\":3},\
        \"content\":[{\"type\":\"text\",\"text\":\"use <GL>xY12ab34CD56ef78GH90\"}]}}\n",
    );
    let out = mask_line(&line, &KnownSecrets::default());
    assert!(out.ends_with('\n'));
    let value: serde_json::Value = serde_json::from_str(out.trim_end()).unwrap();
    assert_eq!(
        value["message"]["content"][0]["text"],
        format!("use {MARKER}")
    );
    assert_eq!(value["uuid"], f("<GL>AAAAAAAAAAAAAAAAAAAA"));
    assert_eq!(value["message"]["usage"]["input_tokens"], 12);
    assert_eq!(value["message"]["model"], "claude-opus-4-8");
}

#[test]
fn a_jsonl_line_without_a_secret_is_kept_byte_for_byte() {
    let line = "{ \"b\": 1,  \"a\": \"plain\" }\n";
    assert!(matches!(
        mask_line(line, &KnownSecrets::default()),
        Cow::Borrowed(_)
    ));
}

#[test]
fn a_line_that_is_no_json_is_masked_as_text_without_breaking_its_quotes() {
    let line = "{\"text\":\"TOKEN=abcdefgh123\\nnext\", \"cut";
    assert_eq!(
        mask_line(line, &KnownSecrets::default()),
        m("{\"text\":\"TOKEN={M}\\nnext\", \"cut")
    );
    let key = f("{\"t\":\"-----BEGIN <PK>-----\\nMIIE\\n-----END <PK>-----\"} x");
    assert_eq!(
        mask_line(&key, &KnownSecrets::default()),
        m("{\"t\":\"{M}\"} x")
    );
}

#[test]
fn a_private_key_header_cut_inside_a_character_does_not_panic() {
    let text = format!("-----BEGIN {} la clé est protégée", "é".repeat(60));
    assert_eq!(mask_text(&text, &KnownSecrets::default()), text);
}

#[test]
fn the_value_of_a_key_naming_a_secret_is_masked() {
    let line = "{\"input\":{\"password\":\"hunter2xyz\",\"headers\":{\"Authorization\":\"Bearer opaque123\"},\"max_tokens\":\"4096\"}}";
    let out = mask_line(line, &KnownSecrets::default());
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["input"]["password"], MARKER);
    assert_eq!(
        value["input"]["headers"]["Authorization"],
        format!("Bearer {MARKER}")
    );
    assert_eq!(value["input"]["max_tokens"], "4096");
}

#[test]
fn the_full_stop_ending_a_sentence_stays_after_the_marker() {
    assert_eq!(
        masked(&f("Pushed using <GL>xY12_ab34-CD56ef78GH90.")),
        m("Pushed using {M}.")
    );
    assert_eq!(
        masked(&f("with <GL>xY12_ab34-CD56ef78GH90. Then")),
        m("with {M}. Then")
    );
    assert_eq!(
        masked("export GITHUB_TOKEN=abc123def456."),
        m("export GITHUB_TOKEN={M}.")
    );
    // A dot inside the token is still part of it.
    assert_eq!(masked(&f("<SKA>api03-AbCd.Ef0123456789xyz.")), m("{M}."));
}

#[test]
fn a_token_cut_short_by_an_ellipsis_is_still_masked() {
    // Long enough with its dots: masked, the dots kept.
    let cut = format!("{}{}...", f("<GL>"), "x".repeat(18));
    assert_eq!(masked(&cut), m("{M}..."));
    assert_eq!(masked("PASSWORD=abcde."), m("PASSWORD={M}."));
}
