// main.rt and ais.rt need the device (vault, network), so this reads their source: the commands
// the dispatch really runs must all be in SCHEMA, ais::SUBCOMMANDS and the help text.
use std::collections::BTreeSet;

const MAIN: &str = include_str!("../src/main.rt");
const AIS: &str = include_str!("../src/ais.rt");

/// The text from the line starting with `start` up to the next line starting with `end`.
fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let i = src.find(start).unwrap_or_else(|| panic!("{start} not found"));
    let j = i + src[i..].find(end).unwrap_or_else(|| panic!("{end} not found"));
    &src[i..j]
}

/// Each "quoted" string in `s`.
fn quoted(s: &str) -> Vec<&str> {
    s.split('"').skip(1).step_by(2).collect()
}

/// Match-arm names: quoted words on lines that begin with `"` or `| "`, before `=>` or ` if `.
fn arms(body: &str) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    for l in body.lines().map(|l| l.trim_start()) {
        if !(l.starts_with('"') || l.starts_with("| \"")) { continue; }
        let head = l.split("=>").next().unwrap().split(" if ").next().unwrap();
        out.extend(quoted(head));
    }
    out
}

fn words(text: &str) -> BTreeSet<&str> {
    text.split(|c: char| !(c.is_ascii_lowercase() || c == '-')).filter(|w| !w.is_empty()).collect()
}

fn subcommands() -> BTreeSet<&'static str> {
    quoted(between(AIS, "pub const SUBCOMMANDS", "];")).into_iter().collect()
}

fn schema() -> Vec<Vec<&'static str>> {
    let body = between(MAIN, "const SCHEMA", "];");
    // One entry per "(" at line start: name, usage, output, effects.
    body.split("\n    (").skip(1).map(quoted).collect()
}

fn run_body() -> &'static str { between(MAIN, "fn run(", "\nfn main(") }

#[test]
fn ais_subcommands_match_dispatch() {
    let mut dispatched = arms(between(AIS, "pub fn command(", "\n}\n"));
    // main.rt runs `ais act` and `ais ask` itself, before ais::command.
    for l in run_body().lines().filter(|l| l.contains("\"ais\" if args.first() == Some(&\"")) {
        dispatched.insert(l.split("Some(&\"").nth(1).unwrap().split('"').next().unwrap());
    }
    assert_eq!(subcommands(), dispatched);
}

#[test]
fn schema_covers_every_builtin() {
    let names: BTreeSet<&str> = schema().iter().map(|e| e[0]).collect();
    let subs = subcommands();
    for a in arms(run_body()) {
        assert!(names.contains(a) || subs.contains(a), "builtin {a} is not in SCHEMA");
    }
    let ais = schema().into_iter().find(|e| e[0] == "ais").unwrap();
    let usage = words(ais[1]);
    for s in &subs { assert!(usage.contains(s), "ais {s} is not in SCHEMA's ais usage"); }
    let net = between(AIS, "fn net_cmd(", "\n}\n");
    for n in ["status", "up", "down", "time", "resolve", "get", "scan", "join", "forget", "tailscale"] {
        assert!(net.contains(&format!("Some(\"{n}\")")) && usage.contains(n), "ais net {n}");
    }
}

#[test]
fn help_lists_every_command() {
    let help = between(run_body(), "\"help\" => {", "Ok(())");
    let shown = words(help);
    for e in schema() {
        if e[0].starts_with('(') { continue; }
        assert!(shown.contains(e[0]), "help is missing {}", e[0]);
    }
    for s in subcommands() { assert!(shown.contains(s), "help is missing ais {s}"); }
    assert!(help.contains("get URL"));
}

#[test]
fn agent_cannot_edit() {
    // The Agent can't type: both of its ways to act refuse `edit` before running anything.
    for f in ["fn act(", "fn agent_act("] {
        let body = between(MAIN, f, "\n}\n");
        let refuse = body.find("if interactive(words)").unwrap_or_else(|| panic!("{f} does not refuse edit"));
        assert!(refuse < body.find("run(sh, words)").unwrap(), "{f} refuses edit too late");
    }
    let list = between(MAIN, "fn interactive(", "\n}\n");
    assert!(list.contains("Some(&\"edit\")"));
}

#[test]
fn pid1_requests_come_only_from_typed_lines() {
    // A Terminal window's shell asks PID 1 only for a line typed at its prompt (main's loop)...
    let main = between(MAIN, "fn main(", "\n}\n");
    assert!(main.contains("let chan = if pty { sys::req_take() } else { -1 };"));
    assert!(main.contains("Some(r) if pty && chan >= 0 => req_ask(chan, r),"));
    assert_eq!(MAIN.matches("req_ask(").count(), 2, "req_ask is called from main's loop only");
    // ...and `ais act` (the Agent, through run) is refused there before anything runs.
    let run = run_body();
    let refuse = run.find("req::parse(words).is_some()").expect("run refuses PID 1's requests in a window");
    assert!(refuse < run.find("let done = match").unwrap());
    assert!(run.contains("\"reboot\" | \"poweroff\" if sh.pid1 && args.is_empty() =>"));
    // aisui takes its end at once, close-on-exec, and never sends.
    let ui = between(MAIN, "fn aisui(", "\n}\n");
    assert!(ui.find("sys::req_take();").unwrap() < ui.find("ui_open()").unwrap());
    // PID 1 takes only the closed set.
    let serve = between(MAIN, "fn req_serve(", "\n}\n");
    assert!(serve.contains("req::decode(&msg)") && !serve.contains("ais::command"));
}

#[test]
fn agent_can_fetch() {
    assert!(between(MAIN, "const AGENT_COMMANDS", "\";").contains("ais net get URL"));
}

#[test]
fn station_terminal_refuses_every_prompting_builtin() {
    // Functions in ais.rt that read the console (or wait on a phone page). The station runs commands
    // (the Terminal's, and in a panel what `ais act` and the Agent run) with stdin from /dev/null, so
    // station::refused must cover every command reaching one (act and agent_act apply it in a panel):
    // first_boot (ais reset), ask_code (login: ais reset, ais resume-ops), net_cmd (ais net join),
    // approve (only through the Agent's gate: ais act, which the Terminal runs with the gate asking in
    // the panel), read_secret and link_setup (ais link setup), choose_model (ais link setup|pair|model),
    // ask_phone (ais net join, ais secret add, link_pair), mail_setup (ais mail setup) and mail_send
    // (ais mail send without --body; with --subject and --body it asks nothing).
    // A new one fails here until it is added to station::refused and this list.
    let mut found = BTreeSet::new();
    for part in AIS.split("\nfn ").chain(AIS.split("\npub fn ")).skip(1) {
        let name = part.split('(').next().unwrap();
        let body = part.split("\n}\n").next().unwrap();
        let reads = ["read_line(", "read_secret(", "ask_phone(", "ask_code(", "choose_model(", "wizard::run(", "wizard::standing_orders(", "ask_yes("];
        if reads.iter().any(|r| body.contains(r) && !body.starts_with(&r[..r.len() - 1])) { found.insert(name); }
    }
    let known: BTreeSet<&str> = ["first_boot", "ask_code", "login", "unseal_login", "net_cmd", "approve", "read_line",
        "read_secret", "choose_model", "link_setup", "link_pair", "secret_cmd", "link_cmd", "command", "boot",
        "mail_setup", "mail_send", "orders_cmd",
        // ask_yes (mission_cmd: ais mission resume's Switch role?) is not refused: /dev/null answers no,
        // which keeps the role, so the station's resume is safe and resumes without switching.
        "ask_yes", "mission_cmd"].into_iter().collect();
    assert!(["first_boot", "net_cmd", "link_setup", "choose_model", "secret_cmd", "approve"].iter().all(|f| found.contains(f)), "{found:?}");
    let extra: Vec<&&str> = found.difference(&known).collect();
    assert!(extra.is_empty(), "new prompting functions in ais.rt: {extra:?}; refuse their commands in station::refused");
    let station = include_str!("../src/station.rt");
    for c in ["(\"ais\", \"link\", \"setup\")", "(\"ais\", \"link\", \"pair\")", "(\"ais\", \"link\", \"model\")",
              "(\"ais\", \"net\", \"join\")", "(\"ais\", \"secret\", \"add\")", "(\"ais\", \"reset\", _)", "(\"ais\", \"resume-ops\", _)",
              "(\"ais\", \"mail\", \"setup\")", "(\"ais\", \"mail\", \"send\") if !words.contains(&\"--body\")",
              "(\"ais\", \"orders\", \"edit\")"] {
        assert!(station.contains(c), "station::refused is missing {c}");
    }
}

#[test]
fn station_panels_act_through_the_gate() {
    // The Agent panel runs the model's actions as ais ask does: agent_act, the gate, the papertrail.
    let turns = between(MAIN, "fn talk_turns(", "\n}\n");
    assert!(turns.contains("agent_act(sh, &ws, say)"), "talk_turns must run actions through agent_act in every Say");
    assert!(!MAIN.contains("PANEL_NO_ACT"), "the Agent panel runs commands now");
    // ESCALATE asks where the command was typed; in a panel only a typed `yes` approves.
    assert!(between(MAIN, "fn gate(", "\n}\n").contains("say.approve("));
    let ask = between(MAIN, "fn approve(&mut self", "\n    }\n");
    assert!(ask.contains("ais::approve()") && ask.contains("== \"yes\""), "{ask}");
    // In a panel, what hangs without a console is refused before the gate: Terminal
    // `ais act ais secret add K`, or the Agent asking for `ais link pair`.
    for f in ["fn act(", "fn agent_act("] {
        let body = between(MAIN, f, "\n}\n");
        let refuse = body.find("station::refused(words)").unwrap_or_else(|| panic!("{f} does not apply station::refused"));
        assert!(refuse < body.find("gate(d, words").unwrap(), "{f} applies station::refused after the gate");
    }
    // choose_model gives up on an empty answer with no default (EOF) instead of asking forever.
    assert!(between(AIS, "fn choose_model(", "\n}\n").contains("_ if a.is_empty() && def.is_empty() => return Err("));
}

#[test]
fn instruments_run_through_the_gate() {
    // Every instrument command: refused if it needs the console, then above Observe only through the
    // gate with Approve? in the panel (even where the policy would proceed), never on auto-refresh;
    // then captured as the Terminal captures.
    let body = between(MAIN, "fn inst_run(", "\n}\n");
    let order = ["station::refused(words)", "if auto && ais::stood_down()", "policy::auto_ok(ais::class(words)) && instrument::quiet(words)", "if auto {", "ais::discretion_for(words, false)", "gate(d, words, &report, &mut say, \"controller\")", "capture_run(sh, words, auto)"];
    let at: Vec<usize> = order.iter().map(|o| body.find(o).unwrap_or_else(|| panic!("inst_run lacks {o}"))).collect();
    assert!(at.windows(2).all(|p| p[0] < p[1]), "{order:?} out of order in inst_run");
    assert!(body.contains("policy::Disposition::Proceed { policy::Disposition::Escalate }"));
    // Every command an instrument runs goes through inst_run; nothing else in main.rt runs one.
    let refresh = between(MAIN, "fn inst_refresh(", "\n}\n");
    assert!(refresh.contains("inst_run(") && !refresh.contains("capture("));
    // Only a quiet refresh keeps the console raw and its keys; everything else is as the Terminal runs it.
    let cap = between(MAIN, "fn capture_run(", "\n}\n");
    assert!(cap.contains("if !quiet && !sys::raw(false)") && cap.contains("if !quiet { sys::raw_flushed(); }"));
    assert!(between(MAIN, "fn terminal_capture(", "\n}\n").contains("capture_run(sh, words, false)"));
    let key = between(MAIN, "fn inst_key(", "\n}\n");
    assert!(key.contains("instrument::fill(") && key.contains("inst_run(") && !key.contains("capture("));
    // Report rows in a panel are masked like mail.
    assert!(between(MAIN, "fn report(&mut self", "\n    }\n").contains("mime::shown("));
    // Vault manifests: read bounded, checked, and auto-refresh of more than Observe refused at load.
    let load = between(AIS, "pub fn instruments(", "\n}\n");
    assert!(load.contains("instrument::parse(") && load.contains("checked("));
    let text = between(AIS, "fn instrument_text(", "\n}\n");
    assert!(text.contains("instrument::MAX_TEXT as u64 + 1") && text.contains("custom_flags(O_NOFOLLOW | O_NONBLOCK)") && text.contains("meta.nlink() > 1"));
    // Nothing refreshes on its own during a standdown, and the station ticks only for a due refresh.
    assert!(between(MAIN, "fn station_loop(", "\n}\n").contains("st.insts.iter().any(|x| x.due != 0)"));
    assert!(between(AIS, "fn checked(", "\n}\n").contains("policy::auto_ok(class("));
}

#[test]
fn panel_question_is_answered_only_by_keys_typed_for_it() {
    // A paste still being typed, a queued middle-click or keys typed ahead must not answer Approve?:
    // the paste child is ended, the mice drained, input flushed, then dropped until 150 ms are quiet;
    // the mouse can't paste while the question is open.
    let quiet = between(MAIN, "fn ask_quiet(", "\n}\n");
    let order = ["m.no_paste = true", "sys::paste_end()", "m.drain()", "sys::raw_flushed()", "input(m, 150)"];
    let at: Vec<usize> = order.iter().map(|o| quiet.find(o).unwrap_or_else(|| panic!("ask_quiet lacks {o}"))).collect();
    assert!(at.windows(2).all(|p| p[0] < p[1]), "{order:?} out of order in ask_quiet");
    let ask = between(MAIN, "fn panel_ask(", "\n}\n");
    assert!(ask.find("ask_quiet(m)").unwrap() < ask.find("next_ev(").unwrap());
    assert!(ask.contains("m.no_paste = false"));
    // aisui's approval (the Mind's Ask) is quieted the same way before it is shown.
    let ui = between(MAIN, "fn ui_ask(", "\n}\n");
    assert!(ui.find("ask_quiet(m)").unwrap() < ui.find("st.pending = Some(").unwrap());
    assert!(between(MAIN, "fn ui_drop(", "\n}\n").contains("m.no_paste = false"));
    assert!(between(MAIN, "fn input(", "\n}\n").contains("mouse::Action::Paste if m.no_paste => true"));
    // The approval head stays pinned above the prompt; too short a panel is not asked in.
    assert!(ask.contains("PANEL_SMALL") && ui.contains("PANEL_SMALL"));
    assert!(between(MAIN, "const PANEL_SMALL", "\";").contains("make the panel bigger (Ctrl+X)"));
    let c = include_str!("../c/rsh_sys.c");
    let reap = between(c, "void rsh_reap(void) {", "\n}\n");
    assert!(reap.contains("if (p == paste_pid) paste_pid = 0;"), "a collected paste pid is forgotten");
}

#[test]
fn agent_mail_rules() {
    // setup and a send without --body ask at the console: refused to the Agent before the gate.
    let asks = between(MAIN, "fn mail_asks(", "\n}\n");
    assert!(asks.contains("\"setup\"") && asks.contains("\"send\"") && asks.contains("--body"));
    assert!(between(MAIN, "fn interactive(", "\n}\n").contains("mail_asks(words)"));
    // What the model is told from `ais mail` / `ais mail read` is wrapped as untrusted.
    // ..clipped first (inside the markers) and with a fresh nonce.
    // (in `told`, which agent_act and the mind's carry both use).
    let told = between(MAIN, "fn told(", "\n}\n");
    assert!(told.contains("policy::untrusted(words, &agent::clip(&out, agent::MAX_OUTPUT - 512), &nonce)"));
    assert!(told.contains("sys::random(8)"));
    assert!(between(MAIN, "fn agent_act(", "\n}\n").contains("told(words, out)"));
    assert!(between(include_str!("../src/mind.rt"), "pub fn carry(", "\n}\n").contains("crate::told(words, out)"));
    // /vault/history never keeps a send's subject or body.
    assert!(between(MAIN, "fn save_history(", "\n}\n").contains("policy::history_ok"));
    // SMTP AUTH only inside a finished TLS handshake.
    let net = include_str!("../src/mailnet.rt");
    let dialog = between(net, "fn smtp_dialog(", "\n}\n");
    let check = dialog.find("refusing to log in without TLS").unwrap();
    assert!(check < dialog.find("AUTH PLAIN {}").unwrap());
    assert!(between(MAIN, "const AGENT_COMMANDS", "\";").contains("ais mail send TO --subject TEXT --body TEXT"));
    // The papertrail never keeps a mail's subject or body.
    assert!(between(AIS, "pub fn log(", "\n}\n").contains("policy::logged(words)"));
    // The password: from the phone into the vault, never printed.
    let setup = between(AIS, "fn mail_setup(", "\n}\n");
    assert!(setup.contains("ask_phone(\"mail\"") && setup.contains("save_secret(\"mail\", &pass)"));
    for f in ["fn mail_setup(", "fn mail_send(", "pub fn mail_cmd(", "fn mail_fetch(", "fn mail_save("] {
        let body = between(AIS, f, "\n}\n");
        for l in body.lines().filter(|l| l.contains("println!") || l.contains("print!") || l.contains("format!")) {
            assert!(!l.contains("pass}") && !l.contains("&pass)") && !l.contains("{pass"), "{f}: {l}");
        }
    }
}

// A mail save with no PATH lands in the working folder: that folder counts for the role and
// mission protection, so `cd /vault/roles; ais mail save 3 1` is asked.
#[test]
fn a_pathless_mail_save_is_protected_by_its_folder() {
    let body = AIS.split("fn agent_limits(").nth(1).expect("agent_limits");
    assert!(body.contains(r#"stage.starts_with(&["ais", "mail", "save"])"#));
    assert!(body.contains("role::protected(&rws)"));
}

#[test]
fn mind_rules() {
    let mind = include_str!("../src/mind.rt");
    // Only the Controller's uid talks to the mind (SO_PEERCRED from unix_accept).
    assert!(between(mind, "pub fn accept_controller(", "\n}\n").contains("uid != token::CONTROLLER_UID"));
    // An approval is read only from the approver connection, for the Ask it answers; never from a stdin.
    let approve = between(mind, "pub fn approve(", "\n}\n");
    assert!(!approve.contains("stdin") && approve.contains("Ev::Approver(Some(ToAgent::Answer(i, yes, tok))) if i == id"));
    assert!(approve.contains("drain_approver(c)") && approve.contains("req::hex_ok(&tok, token::TOKEN_BYTES * 2)"));
    // Ids fit the wire's 9 digits.
    assert!(mind.contains("const MAX_ID: u32 = 999_999_999;") && approve.contains("if id >= MAX_ID { 1 } else { id + 1 }"));
    // Every root step needs a token, whatever `escalation` let through.
    let carry = between(mind, "pub fn carry(", "\n}\n");
    assert!(carry.contains("if c.token.is_none()") && carry.contains("c.token.take()"));
    // agent_act hands every allowed step to the mind, and a token is for its own step only.
    let act = between(MAIN, "fn agent_act(", "\n}\n");
    assert!(act.contains("if let Say::Sock(c) = say { return mind::carry(sh, words, tag, c); }"));
    assert!(act.find("c.token = None").unwrap() < act.find("gate(d, words").unwrap());
    // The mind's journal is its own: not the vault's, not the agent's (D-T3-10).
    assert!(mind.contains("const UNDO_DIR: &str = \"/vault/agent/.undo\";") && !mind.contains("AGENT_DIR"));
}

#[test]
fn aisui_approves_only_by_ais_approve_and_mints_for_the_bytes_shown() {
    let c = between(MAIN, "fn ui_control(", "\n}\n");
    // One approval per Super press, read before it is used up; the first refused attempt cancels.
    assert!(c.find("sys::wl_super_ms()").unwrap() < c.find("sys::wl_super_take()").unwrap());
    assert!(c.contains("v.cancels()") && c.contains("ui_deny(st, m, v.text())"));
    // 32 random bytes, a Grant bound to the Ask's own bytes, never run on the loop's time.
    assert!(c.contains("sys::random(token::TOKEN_BYTES)") && c.contains("req::hex(&root)"));
    assert!(c.contains("thread::spawn(move || aisd::call(&r, None))"));
    let a = between(MAIN, "fn ui_ask(", "\n}\n");
    assert!(a.contains("req::inner(&req::hex(&root)).filter(|r| req::encode(r) == root)"));
    assert!(a.contains(".filter(|l| !l.starts_with(\"Root request\"))"));
    // An Ask brings the Agent panel on screen before "too small" can deny it (review I1); the
    // approval's clock starts when the prompt is drawn, not when the Ask came.
    assert!(a.find("if !agent_show(st, &full)").unwrap() < a.find("PANEL_SMALL").unwrap());
    let show = between(MAIN, "fn agent_show(", "\n}\n");
    assert!(show.contains("st.layout.open(station::Slot::Agent") && show.contains("st.layout.max = Some(station::Slot::Agent)"));
    assert!(a.contains("st.pending = Some((id, root, Instant::now(), None))"));
    assert!(between(MAIN, "fn station_draw(", "\n}\n").contains("*shown = Some(Instant::now())"));
    assert!(c.contains("and_then(|p| p.3).map(|t| t.elapsed()"));
    // One aisui under niri: a live one (this very program, by /proc/PID/exe) is brought to the front;
    // any other listener is replaced with a warning (review M3, N1, N2). The console is PID 1's.
    let ui = between(MAIN, "fn aisui(", "\n}\n");
    assert!(ui.contains("(wl_path(), env::var(\"XDG_RUNTIME_DIR\"))"));
    assert!(ui.contains("sys::peer_cred(fd)") && ui.contains("session::exe_link(") && ui.contains("exe(\"self\")"));
    assert!(ui.find("if ours {").unwrap() < ui.find("base_io::focus_ais();").unwrap());
    assert!(include_str!("../src/base_io.rt").contains("\"niri\", \"msg\", \"action\", \"focus-workspace\", \"1\""));
    // One Grant at a time (review M2).
    assert!(c.find("st.granting.is_some()").unwrap() < c.find("st.granting = Some(").unwrap());
    // A Cancel drops only its own prompt.
    assert!(a.contains("is_some_and(|p| p.0 == id)"));
    // Typed keys only deny.
    assert!(between(MAIN, "fn station_loop(", "\n}\n").contains("editor::Key::Esc | editor::Key::Quit | editor::Key::Char('n')"));
}
