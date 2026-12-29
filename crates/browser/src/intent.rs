//! The form-submission gate (ARCHITECTURE.md D8, 9.3) and the navigation hold rules
//! (13.3 "Approvals raised during a call"). Pure logic, no I/O.
//!
//! 1. *Intent, before the action* ([`click_intent`], [`enter_intent`]): a click that
//!    resolves to a submit control, Enter in a form field, any button click or Enter after
//!    the agent typed on the page, any button whose label is a consequential verb. Each
//!    makes the action always-ask.
//! 2. *Enforcement* ([`decide`]): every non-GET navigation and every form-submission
//!    navigation is held until approved. A held navigation that matches the submit intent
//!    approved for the call in progress ([`intent_matches`]) is released without a second
//!    prompt; any other raises its own always-ask approval. A top-level navigation that
//!    leaves the granted site is held too.

use serde::{Deserialize, Serialize};

/// What the tool learned about an element from the page, in an isolated world the page's
/// scripts cannot reach. Labels and attributes are still chosen by the page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ElementInfo {
    /// Lowercase tag name.
    pub tag: String,
    /// Lowercase `type` attribute (inputs and buttons).
    pub input_type: String,
    /// Lowercase `role` attribute.
    pub role: String,
    /// The visible label: aria-label, a button's value, an input's label or placeholder,
    /// text, title or alt, trimmed. Never what a field holds.
    pub label: String,
    /// A submit button or submit/image input that belongs to a form.
    pub is_submit_control: bool,
    /// Inside a form, or associated with one.
    pub in_form: bool,
    /// The submission method (`get`, `post`, `dialog`), if a form is involved.
    pub form_method: Option<String>,
    /// The absolute submission URL, if a form is involved.
    pub form_action: Option<String>,
    /// A button, a button-like input, or an element with role button or menu item.
    pub is_button_like: bool,
    /// A text field, text area or editable element.
    pub is_editable: bool,
    /// A link with an `href`.
    pub is_link: bool,
    /// The link's absolute `href`.
    pub href: Option<String>,
    /// Disabled by the browser, so a click does nothing. `aria-disabled` only says so: such
    /// a control still works and does not count.
    pub disabled: bool,
    /// The focused element is inside a frame the tool cannot look into.
    pub opaque_frame: bool,
    /// The label of the form's default button (its first submit control), which Enter in
    /// one of the form's fields presses. Empty outside a form or when there is none.
    pub form_submit_label: String,
    /// Everything a button or link says: its text read with and without the gaps between its
    /// parts, its aria-label, title and value, and the names of the pictures in it. What a
    /// person reads on it may be any of these, so each is judged like the label.
    pub says: Vec<String>,
    /// The same for the form's default button.
    pub form_submit_says: Vec<String>,
}

impl ElementInfo {
    /// The label and everything else the control says.
    fn all_words(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.label)
            .chain(&self.says)
            .map(String::as_str)
    }

    /// What the control says that its label leaves out, for the card. The same words read a
    /// second time are left out.
    pub(crate) fn beyond_label(&self) -> Vec<&str> {
        let mut known = vec![words(&self.label)];
        let mut out = Vec::new();
        for said in &self.says {
            let said_words = words(said);
            if said_words.is_empty() || known.iter().any(|k| has_phrase(k, &said_words)) {
                continue;
            }
            known.push(said_words);
            out.push(said.as_str());
        }
        out
    }
}

/// Why an action may submit something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "detail")]
pub enum SubmitReason {
    /// The click resolves to a form's submit control.
    SubmitControl,
    /// Enter pressed in a form field.
    EnterInFormField,
    /// A button click after the agent typed on this page.
    ButtonAfterTyping,
    /// Enter after the agent typed on this page.
    EnterAfterTyping,
    /// A button whose label is a consequential verb (the verb).
    ConsequentialLabel(String),
    /// Focus is in an embedded frame the tool cannot inspect.
    OpaqueFocus,
}

impl SubmitReason {
    /// One sentence for the approval card.
    pub fn describe(&self) -> String {
        match self {
            Self::SubmitControl => "This clicks a form's submit button.".into(),
            Self::EnterInFormField => "Enter in a form field usually submits the form.".into(),
            Self::ButtonAfterTyping => {
                "The agent typed on this page; a button click now may send what was typed."
                    .into()
            }
            Self::EnterAfterTyping => {
                "The agent typed on this page; Enter now may send what was typed.".into()
            }
            Self::ConsequentialLabel(verb) => {
                format!("The button's label says \"{verb}\", which usually acts on your behalf.")
            }
            Self::OpaqueFocus => {
                "Focus is inside an embedded frame the tool cannot inspect, so this key may submit something or press a button there.".into()
            }
        }
    }
}

/// Labels that usually commit something on the user's behalf. Matched as whole words or
/// phrases after lower-casing and replacing punctuation with spaces.
/// Covers English, Spanish, French, German, Portuguese and Italian (0.6.0 E4.4);
/// other languages still get the submit-control, typed-on-page and request-hold rules.
const CONSEQUENTIAL: &[&str] = &[
    // English
    "buy",
    "buy now",
    "pay",
    "pay now",
    "purchase",
    "checkout",
    "check out",
    "place order",
    "order",
    "send",
    "submit",
    "delete",
    "remove",
    "confirm",
    "sign up",
    "signup",
    "register",
    "log in",
    "login",
    "sign in",
    "signin",
    "post",
    "publish",
    "transfer",
    "donate",
    "subscribe",
    "book",
    "reserve",
    "apply",
    "authorize",
    "authorise",
    "approve",
    "withdraw",
    "reply",
    "share",
    // Spanish
    "comprar",
    "compra",
    "comprar ahora",
    "pagar",
    "paga",
    "pagar ahora",
    "finalizar compra",
    "realizar pedido",
    "hacer pedido",
    "pedir",
    "enviar",
    "envía",
    "entregar",
    "eliminar",
    "borrar",
    "quitar",
    "confirmar",
    "confirma",
    "registrarse",
    "regístrate",
    "iniciar sesión",
    "acceder",
    "publicar",
    "transferir",
    "donar",
    "suscribirse",
    "suscríbete",
    "reservar",
    "solicitar",
    "autorizar",
    "aprobar",
    "retirar",
    "responder",
    "compartir",
    // French
    "acheter",
    "achète",
    "acheter maintenant",
    "payer",
    "paie",
    "payer maintenant",
    "commander",
    "passer commande",
    "valider la commande",
    "envoyer",
    "envoie",
    "soumettre",
    "supprimer",
    "effacer",
    "retirer",
    "confirmer",
    "confirme",
    "s inscrire",
    "inscrire",
    "se connecter",
    "connexion",
    "publier",
    "transférer",
    "virer",
    "faire un don",
    "donner",
    "s abonner",
    "abonner",
    "réserver",
    "postuler",
    "autoriser",
    "approuver",
    "répondre",
    "partager",
    // German
    "kaufen",
    "jetzt kaufen",
    "bezahlen",
    "zahlen",
    "jetzt bezahlen",
    "zur kasse",
    "bestellen",
    "bestellung aufgeben",
    "zahlungspflichtig bestellen",
    "senden",
    "absenden",
    "abschicken",
    "einreichen",
    "löschen",
    "entfernen",
    "bestätigen",
    "registrieren",
    "anmelden",
    "einloggen",
    "veröffentlichen",
    "überweisen",
    "spenden",
    "abonnieren",
    "buchen",
    "reservieren",
    "bewerben",
    "autorisieren",
    "genehmigen",
    "abheben",
    "antworten",
    "teilen",
    // Portuguese
    "compre",
    "comprar agora",
    "pague",
    "pagar agora",
    "fazer pedido",
    "encomendar",
    "envie",
    "submeter",
    "excluir",
    "apagar",
    "remover",
    "cadastrar",
    "cadastre se",
    "registrar",
    "entrar",
    "iniciar sessão",
    "doar",
    "assinar",
    "inscrever se",
    "candidatar se",
    "aprovar",
    "sacar",
    "compartilhar",
    // Italian
    "acquista",
    "acquistare",
    "acquista ora",
    "comprare",
    "pagare",
    "paga ora",
    "completa ordine",
    "effettua ordine",
    "ordina",
    "ordinare",
    "invia",
    "inviare",
    "elimina",
    "eliminare",
    "cancella",
    "cancellare",
    "rimuovi",
    "rimuovere",
    "conferma",
    "confermare",
    "registrati",
    "registrarsi",
    "iscriviti",
    "accedi",
    "accedere",
    "pubblica",
    "pubblicare",
    "trasferisci",
    "trasferire",
    "dona",
    "donare",
    "abbonati",
    "abbonarsi",
    "prenota",
    "prenotare",
    "candidati",
    "autorizza",
    "autorizzare",
    "approva",
    "approvare",
    "preleva",
    "prelevare",
    "rispondi",
    "condividi",
    "condividere",
];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Whether `phrase` stands in `words`, word for word.
fn has_phrase(words: &[String], phrase: &[String]) -> bool {
    words.windows(phrase.len()).any(|window| window == phrase)
}

/// The consequential verb in `label`, if any (whole words only: "Payment details" does
/// not match "pay").
pub fn consequential_verb(label: &str) -> Option<&'static str> {
    let label_words = words(label);
    if label_words.is_empty() {
        return None;
    }
    // Longest phrases first, so "place order" wins over "order".
    let mut verbs: Vec<&'static str> = CONSEQUENTIAL.to_vec();
    verbs.sort_by_key(|v| std::cmp::Reverse(v.len()));
    verbs.into_iter().find(|verb| {
        let verb_words = words(verb);
        has_phrase(&label_words, &verb_words)
    })
}

/// D8 intent for a click on `el`. `typed` says whether the agent typed on this page.
pub fn click_intent(el: &ElementInfo, typed: bool) -> Option<SubmitReason> {
    if el.disabled {
        return None;
    }
    if el.is_submit_control {
        return Some(SubmitReason::SubmitControl);
    }
    if el.is_button_like && typed {
        return Some(SubmitReason::ButtonAfterTyping);
    }
    if el.is_button_like
        && let Some(verb) = el.all_words().find_map(consequential_verb)
    {
        return Some(SubmitReason::ConsequentialLabel(verb.to_string()));
    }
    None
}

/// Whether Enter on `el` presses the default button of its form: a text field, and any
/// other input too (a checkbox, a radio button, a slider).
fn enter_submits_from(el: &ElementInfo) -> bool {
    el.is_editable || el.tag == "input"
}

/// D8 intent for a key press, given the focused element (`None` when nothing in
/// particular has focus). Enter in a form field, Enter after typing, and Enter or Space on
/// a button that [`click_intent`] would flag.
///
/// The key is judged as [`crate::keys::parse_key`] reads it, which is exactly what
/// `browser_press_key` presses: `" Enter"` or `"shift + enter"` are Enter too. A key that
/// does not parse is never pressed, so it has no intent.
pub fn key_intent(key: &str, focused: Option<&ElementInfo>, typed: bool) -> Option<SubmitReason> {
    let Ok(press) = crate::keys::parse_key(key) else {
        return None;
    };
    let is_enter = press.key == "Enter";
    let is_space = press.key == " ";
    if !is_enter && !is_space {
        return None;
    }
    if let Some(el) = focused {
        // Focus inside a frame the tool cannot look into: Enter may submit, and Space
        // presses whatever button has the focus there, whose label nobody can check.
        if el.opaque_frame {
            return Some(SubmitReason::OpaqueFocus);
        }
        if el.is_button_like || el.is_submit_control {
            return click_intent(el, typed);
        }
        if is_enter && el.in_form && enter_submits_from(el) {
            return Some(SubmitReason::EnterInFormField);
        }
    }
    if is_enter && typed {
        return Some(SubmitReason::EnterAfterTyping);
    }
    None
}

// ---- Allow all (0.0.4) ---------------------------------------------------------------
//
// In Allow all an ordinary form submission, typing then Enter, and "Submit", "Confirm",
// "Search", "Next", "Log in" or "Sign up" are let through without a card. What still asks
// is a control whose label says it spends money, destroys something or publishes
// (`policy::allow_all::web_label`), and a key sent where nothing can be looked at.

/// Why a click on `el` still asks in Allow all, if it does: its label says it pays,
/// buys, orders, transfers, deletes, sends, posts or publishes. Buttons, submit controls
/// and links count: a link drawn as a "Delete" button is one to the person looking at it.
pub fn click_keeps_asking(el: &ElementInfo) -> Option<policy::KeepAsking> {
    if el.disabled || !(el.is_button_like || el.is_submit_control || el.is_link) {
        return None;
    }
    strictest(el.all_words())
}

/// Why a control that says all of `texts` still asks in Allow all, if it does.
fn strictest<'a>(texts: impl Iterator<Item = &'a str>) -> Option<policy::KeepAsking> {
    let mut found = None;
    for text in texts {
        match policy::allow_all::web_label(text) {
            Some(policy::KeepAsking::Destroy) => return Some(policy::KeepAsking::Destroy),
            other => found = found.or(other),
        }
    }
    found
}

/// Why Enter in the field `el` still asks in Allow all, if it does: the form's own
/// submit button, which Enter presses, has such a label.
pub fn submit_keeps_asking(el: &ElementInfo) -> Option<policy::KeepAsking> {
    if !el.in_form {
        return None;
    }
    strictest(
        std::iter::once(&el.form_submit_label)
            .chain(&el.form_submit_says)
            .map(String::as_str),
    )
}

/// Why a key press still asks in Allow all, if it does. Enter or Space on a control a
/// click would ask for, Enter in a field of a form whose submit button says so, and any
/// key that lands inside a frame the tool cannot look into (whatever it presses there
/// cannot be checked).
pub fn key_keeps_asking(key: &str, focused: Option<&ElementInfo>) -> Option<policy::KeepAsking> {
    let el = focused?;
    if el.opaque_frame {
        return Some(policy::KeepAsking::Hidden);
    }
    let press = crate::keys::parse_key(key).ok()?;
    let is_enter = press.key == "Enter";
    let is_space = press.key == " ";
    if !is_enter && !is_space {
        return None;
    }
    if el.is_button_like || el.is_submit_control || (is_enter && el.is_link) {
        return click_keeps_asking(el);
    }
    if is_enter && enter_submits_from(el) {
        return submit_keeps_asking(el);
    }
    None
}

/// The submit intent the user approved with an always-ask card, carried in the action's
/// payload and matched against held navigations during the call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitIntent {
    /// Why the card was shown.
    pub reason: SubmitReason,
    /// The tab (target id) the action runs in.
    pub tab: String,
    /// The expected method, when a form is involved.
    pub method: Option<String>,
    /// Where the submission goes: the form's action origin, or the frame's own origin
    /// when the target is not known in advance.
    pub target_origin: String,
}

/// What [`decide`] needs to know about one paused request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PausedRequest {
    /// The tab (target id) the request belongs to.
    pub tab: String,
    /// The tab that opened this one, for pop-ups.
    pub opener_tab: Option<String>,
    /// HTTP method, upper case.
    pub method: String,
    /// The request's origin (`scheme://host[:port]`).
    pub origin: String,
    /// The main frame of its tab (not a sub-frame).
    pub top_level: bool,
    /// A document request (navigation), not XHR or fetch.
    pub is_document: bool,
    /// The page reported this navigation as a form submission.
    pub form_submission: bool,
    /// Strict mode is on for the frame's site (background requests are held too).
    pub strict: bool,
    /// The redirect hop of a request already released (its request id).
    pub redirect_of_released: bool,
}

impl PausedRequest {
    /// A submission in D8's sense: any non-GET navigation, or a form submission.
    pub fn is_submission(&self) -> bool {
        let safe = matches!(self.method.as_str(), "GET" | "HEAD" | "OPTIONS");
        if self.is_document {
            !safe || self.form_submission
        } else {
            self.strict && !safe
        }
    }
}

/// The call in progress, as far as held navigations are concerned.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallView {
    /// The approved submit intent, unless already used.
    pub intent: Option<SubmitIntent>,
    /// The origin an approved `browser_navigate` / `browser_back` goes to, and its tab.
    pub expected_navigation: Option<(String, String)>,
}

/// Why a request is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HoldKind {
    /// A non-GET navigation or a form submission (D8).
    Submission,
    /// A top-level navigation that leaves the granted site.
    LeavesSite,
    /// A background non-GET request on a strict-mode site.
    Background,
}

/// What to do with a paused request whose scheme and address already passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Let it through.
    Continue,
    /// Let it through: it is the submission the user approved for this call (the intent
    /// is used up).
    ContinueUsingIntent,
    /// Let it through: it is the navigation the user approved for this call; the tab's
    /// granted site becomes its origin.
    ContinueApprovedNavigation,
    /// Hold it and ask.
    Hold(HoldKind),
}

/// Whether a held submission is the one approved for the call in progress.
pub fn intent_matches(intent: &SubmitIntent, req: &PausedRequest) -> bool {
    let same_tab = req.tab == intent.tab || req.opener_tab.as_deref() == Some(intent.tab.as_str());
    let method_ok = intent
        .method
        .as_deref()
        .is_none_or(|m| m.eq_ignore_ascii_case(&req.method));
    same_tab && method_ok && req.origin == intent.target_origin
}

/// `granted` with `http` upgraded to `https` on the same host and default port; an
/// upgrade sends nothing new anywhere.
fn is_https_upgrade(granted: &str, origin: &str) -> bool {
    granted
        .strip_prefix("http://")
        .zip(origin.strip_prefix("https://"))
        .is_some_and(|(a, b)| !a.contains(':') && a == b)
}

/// The hold rules for one paused request (scheme and address checks come first and are
/// not repeated here). `granted_site` is the site the tab's grant covers.
pub fn decide(req: &PausedRequest, granted_site: Option<&str>, call: &CallView) -> Verdict {
    if req.is_submission() {
        if let Some(intent) = &call.intent
            && intent_matches(intent, req)
        {
            return Verdict::ContinueUsingIntent;
        }
        if req.redirect_of_released && granted_site == Some(req.origin.as_str()) {
            // A 307/308 hop of a submission that was already approved, staying on the site.
            return Verdict::Continue;
        }
        return Verdict::Hold(if req.is_document {
            HoldKind::Submission
        } else {
            HoldKind::Background
        });
    }
    if !req.is_document || !req.top_level {
        return Verdict::Continue;
    }
    if let Some(granted) = granted_site
        && (granted == req.origin || is_https_upgrade(granted, &req.origin))
    {
        return Verdict::Continue;
    }
    if let Some((origin, tab)) = &call.expected_navigation
        && *origin == req.origin
        && (*tab == req.tab || req.opener_tab.as_ref() == Some(tab))
    {
        return Verdict::ContinueApprovedNavigation;
    }
    Verdict::Hold(HoldKind::LeavesSite)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(label: &str) -> ElementInfo {
        ElementInfo {
            tag: "button".into(),
            label: label.into(),
            is_button_like: true,
            ..Default::default()
        }
    }

    #[test]
    fn consequential_verbs_match_whole_words_only() {
        for (label, verb) in [
            ("Buy now", Some("buy now")),
            ("Pay", Some("pay")),
            ("Payment details", None),
            ("Send message", Some("send")),
            ("Submit", Some("submit")),
            ("DELETE ACCOUNT", Some("delete")),
            ("Confirm", Some("confirm")),
            ("Place order", Some("place order")),
            ("Order history", Some("order")),
            ("Sign up for free", Some("sign up")),
            ("Log-in", Some("log in")),
            ("Login", Some("login")),
            ("Post", Some("post")),
            ("Posting guidelines", None),
            ("Transfer funds", Some("transfer")),
            ("Proceed to checkout", Some("checkout")),
            ("Next", None),
            ("Search", None),
            ("Show more", None),
            ("", None),
        ] {
            assert_eq!(consequential_verb(label), verb, "{label}");
        }
    }

    /// An `aria-label` or an odd reading of the text hides nothing: all a control says counts.
    #[test]
    fn everything_a_control_says_is_judged() {
        use policy::KeepAsking::{Destroy, Publish};
        let says = |texts: &[&str]| ElementInfo {
            says: texts.iter().map(|t| t.to_string()).collect(),
            ..button("Options")
        };
        let el = says(&["Placeorder", "Place order", "Options"]);
        assert_eq!(
            click_intent(&el, false),
            Some(SubmitReason::ConsequentialLabel("place order".into()))
        );
        assert_eq!(click_keeps_asking(&el), Some(Publish));
        assert_eq!(key_keeps_asking("Enter", Some(&el)), Some(Publish));
        // The strictest one names the reason.
        let el = says(&["Buy", "Delete"]);
        assert_eq!(click_keeps_asking(&el), Some(Destroy));
        assert_eq!(click_intent(&says(&["More"]), false), None);
        assert_eq!(click_keeps_asking(&says(&["More"])), None);

        let field = ElementInfo {
            tag: "input".into(),
            is_editable: true,
            in_form: true,
            form_submit_label: "Placeorder".into(),
            form_submit_says: vec!["Place order".into()],
            ..Default::default()
        };
        assert_eq!(submit_keeps_asking(&field), Some(Publish));

        let el = says(&[
            "Options",
            "Delete account",
            "delete  account!",
            "account",
            "★",
        ]);
        assert_eq!(el.beyond_label(), ["Delete account"]);
    }

    /// Allow all, rule 5: what a click, Enter in a field or a key press still asks for.
    #[test]
    fn allow_all_asks_for_labels_that_spend_destroy_or_publish() {
        use policy::KeepAsking::{Destroy, Hidden, Publish};
        let submit = |label: &str| ElementInfo {
            tag: "button".into(),
            label: label.into(),
            is_button_like: true,
            is_submit_control: true,
            in_form: true,
            form_submit_label: label.into(),
            ..Default::default()
        };
        let link = |label: &str| ElementInfo {
            tag: "a".into(),
            label: label.into(),
            is_link: true,
            href: Some("https://shop.example/x".into()),
            ..Default::default()
        };
        // Clicks: the control's own label.
        for (el, expected) in [
            (button("Pay now"), Some(Publish)),
            (button("Buy"), Some(Publish)),
            (button("Purchase"), Some(Publish)),
            (button("Place order"), Some(Publish)),
            (button("Proceed to checkout"), Some(Publish)),
            (button("Transfer funds"), Some(Publish)),
            (button("Send"), Some(Publish)),
            (button("Post"), Some(Publish)),
            (button("Publish"), Some(Publish)),
            (button("Delete account"), Some(Destroy)),
            (button("Remove"), Some(Destroy)),
            (submit("Pay now"), Some(Publish)),
            (submit("Delete"), Some(Destroy)),
            (link("Delete"), Some(Destroy)),
            (link("Checkout"), Some(Publish)),
            // Ordinary submissions and the labels that never ask on their own.
            (button("Submit"), None),
            (button("Confirm"), None),
            (button("Search"), None),
            (button("Next"), None),
            (button("Log in"), None),
            (button("Sign up"), None),
            (button("Show more"), None),
            (submit("Search"), None),
            (submit("Submit"), None),
            (submit(""), None),
            (link("Payment details"), None),
            (link("About us"), None),
        ] {
            assert_eq!(click_keeps_asking(&el), expected, "{}", el.label);
        }
        // A disabled control does nothing; text that is not a control is not a button.
        let mut disabled = button("Pay now");
        disabled.disabled = true;
        assert_eq!(click_keeps_asking(&disabled), None);
        let paragraph = ElementInfo {
            tag: "p".into(),
            label: "You can delete your order here".into(),
            ..Default::default()
        };
        assert_eq!(click_keeps_asking(&paragraph), None);

        // Enter in a field: the label of the form's own submit button.
        let field = |submit_label: &str| ElementInfo {
            tag: "input".into(),
            input_type: "text".into(),
            is_editable: true,
            in_form: true,
            form_method: Some("post".into()),
            form_submit_label: submit_label.into(),
            ..Default::default()
        };
        assert_eq!(submit_keeps_asking(&field("Place order")), Some(Publish));
        assert_eq!(submit_keeps_asking(&field("Delete")), Some(Destroy));
        assert_eq!(submit_keeps_asking(&field("Search")), None);
        assert_eq!(submit_keeps_asking(&field("")), None);
        let loose = ElementInfo {
            in_form: false,
            ..field("Pay")
        };
        assert_eq!(
            submit_keeps_asking(&loose),
            None,
            "no form, nothing to submit"
        );

        // Key presses.
        assert_eq!(
            key_keeps_asking("Enter", Some(&field("Pay now"))),
            Some(Publish)
        );
        assert_eq!(
            key_keeps_asking("shift + enter", Some(&field("Pay now"))),
            Some(Publish)
        );
        assert_eq!(key_keeps_asking("Enter", Some(&field("Search"))), None);
        assert_eq!(key_keeps_asking("Tab", Some(&field("Pay now"))), None);
        assert_eq!(key_keeps_asking("a", Some(&field("Pay now"))), None);
        assert_eq!(
            key_keeps_asking("Enter", Some(&button("Buy now"))),
            Some(Publish)
        );
        assert_eq!(
            key_keeps_asking("Space", Some(&button("Delete"))),
            Some(Destroy)
        );
        assert_eq!(key_keeps_asking("Enter", Some(&button("Next"))), None);
        assert_eq!(
            key_keeps_asking("Enter", Some(&link("Delete"))),
            Some(Destroy)
        );
        assert_eq!(
            key_keeps_asking("Space", Some(&link("Delete"))),
            None,
            "Space scrolls"
        );
        assert_eq!(key_keeps_asking("Enter", None), None);
        // Inside a frame the tool cannot look into, nothing can be checked.
        let opaque = ElementInfo {
            opaque_frame: true,
            ..Default::default()
        };
        for key in ["Enter", "Space", "a", "Tab"] {
            assert_eq!(
                key_keeps_asking(key, Some(&opaque)),
                Some(Hidden),
                "{key:?}"
            );
        }
    }

    #[test]
    fn submit_controls_always_ask() {
        let el = ElementInfo {
            tag: "button".into(),
            label: "Go".into(),
            is_submit_control: true,
            is_button_like: true,
            in_form: true,
            ..Default::default()
        };
        assert_eq!(click_intent(&el, false), Some(SubmitReason::SubmitControl));
    }

    #[test]
    fn button_after_typing_asks_but_not_before() {
        let el = button("Next");
        assert_eq!(click_intent(&el, false), None);
        assert_eq!(
            click_intent(&el, true),
            Some(SubmitReason::ButtonAfterTyping)
        );
        // A plain link after typing is not a button.
        let link = ElementInfo {
            tag: "a".into(),
            label: "Next".into(),
            is_link: true,
            ..Default::default()
        };
        assert_eq!(click_intent(&link, true), None);
    }

    #[test]
    fn consequential_buttons_ask_even_without_typing() {
        assert_eq!(
            click_intent(&button("Delete"), false),
            Some(SubmitReason::ConsequentialLabel("delete".into()))
        );
        // A link labelled "Delete" is a GET link; D8 lists those as not caught.
        let link = ElementInfo {
            tag: "a".into(),
            label: "Delete".into(),
            is_link: true,
            ..Default::default()
        };
        assert_eq!(click_intent(&link, false), None);
        let mut disabled = button("Delete");
        disabled.disabled = true;
        assert_eq!(click_intent(&disabled, true), None);
    }

    #[test]
    fn enter_rules() {
        let field = ElementInfo {
            tag: "input".into(),
            input_type: "text".into(),
            is_editable: true,
            in_form: true,
            ..Default::default()
        };
        assert_eq!(
            key_intent("Enter", Some(&field), false),
            Some(SubmitReason::EnterInFormField)
        );
        let loose_field = ElementInfo {
            in_form: false,
            ..field.clone()
        };
        assert_eq!(key_intent("Enter", Some(&loose_field), false), None);
        assert_eq!(
            key_intent("Enter", Some(&loose_field), true),
            Some(SubmitReason::EnterAfterTyping)
        );
        assert_eq!(
            key_intent("Enter", None, true),
            Some(SubmitReason::EnterAfterTyping)
        );
        assert_eq!(key_intent("Enter", None, false), None);
        assert_eq!(key_intent("Tab", Some(&field), true), None);
        assert_eq!(key_intent("Control+A", Some(&field), true), None);
        // Enter or Space on a flagged button is a click on it.
        assert_eq!(
            key_intent("Space", Some(&button("Pay")), false),
            Some(SubmitReason::ConsequentialLabel("pay".into()))
        );
        assert_eq!(key_intent("Space", Some(&field), true), None);
        let opaque = ElementInfo {
            opaque_frame: true,
            ..Default::default()
        };
        assert_eq!(
            key_intent("Enter", Some(&opaque), false),
            Some(SubmitReason::OpaqueFocus)
        );
    }

    /// Browsers submit a form for Enter on its checkboxes, radio buttons and sliders too.
    #[test]
    fn enter_on_any_input_of_a_form_may_submit_it() {
        for input_type in ["checkbox", "radio", "range"] {
            let mut el = ElementInfo {
                tag: "input".into(),
                input_type: input_type.into(),
                in_form: true,
                form_submit_label: "Place order".into(),
                ..Default::default()
            };
            assert_eq!(
                key_intent("Enter", Some(&el), false),
                Some(SubmitReason::EnterInFormField),
                "{input_type}"
            );
            assert!(
                key_keeps_asking("Enter", Some(&el)).is_some(),
                "{input_type}"
            );
            // Space only ticks it, and outside a form there is nothing to submit.
            assert_eq!(key_intent("Space", Some(&el), false), None);
            assert_eq!(key_keeps_asking("Space", Some(&el)), None);
            el.in_form = false;
            assert_eq!(key_intent("Enter", Some(&el), false), None);
            assert_eq!(key_keeps_asking("Enter", Some(&el)), None);
        }
    }

    #[test]
    fn the_key_judged_is_the_key_pressed() {
        // Review fix: parse_key trims what the model typed, so the intent check must
        // judge the same key, or " Enter" presses Enter without a card.
        let field = ElementInfo {
            tag: "input".into(),
            is_editable: true,
            in_form: true,
            ..Default::default()
        };
        for key in [
            " Enter",
            "Enter ",
            "\tEnter\n",
            "RETURN",
            "Shift + Enter",
            "Control+Enter",
        ] {
            assert_eq!(
                key_intent(key, Some(&field), false),
                Some(SubmitReason::EnterInFormField),
                "{key:?}"
            );
            assert_eq!(
                key_intent(key, None, true),
                Some(SubmitReason::EnterAfterTyping),
                "{key:?}"
            );
        }
        assert_eq!(
            key_intent(" Space ", Some(&button("Pay")), false),
            Some(SubmitReason::ConsequentialLabel("pay".into()))
        );
        // Keys that do not parse are never pressed.
        assert_eq!(key_intent("Enter+", Some(&field), true), None);
        assert_eq!(key_intent("Hyper+Enter", Some(&field), true), None);
    }

    #[test]
    fn space_in_a_frame_the_tool_cannot_see_into_asks() {
        // Review fix: Space presses the focused button inside the frame, whose label
        // cannot be checked, so it fails closed like Enter.
        let opaque = ElementInfo {
            opaque_frame: true,
            ..Default::default()
        };
        assert_eq!(
            key_intent("Space", Some(&opaque), false),
            Some(SubmitReason::OpaqueFocus)
        );
        assert_eq!(key_intent("Tab", Some(&opaque), false), None);
        assert_eq!(key_intent("a", Some(&opaque), false), None);
    }

    fn req(method: &str, origin: &str) -> PausedRequest {
        PausedRequest {
            tab: "T1".into(),
            opener_tab: None,
            method: method.into(),
            origin: origin.into(),
            top_level: true,
            is_document: true,
            form_submission: false,
            strict: false,
            redirect_of_released: false,
        }
    }

    fn intent(origin: &str, method: Option<&str>) -> SubmitIntent {
        SubmitIntent {
            reason: SubmitReason::SubmitControl,
            tab: "T1".into(),
            method: method.map(str::to_string),
            target_origin: origin.into(),
        }
    }

    const A: &str = "https://a.example";
    const B: &str = "https://b.example";

    #[test]
    fn same_site_get_navigation_continues() {
        assert_eq!(
            decide(&req("GET", A), Some(A), &CallView::default()),
            Verdict::Continue
        );
    }

    #[test]
    fn leaving_the_site_is_held_unless_it_is_the_approved_navigation() {
        assert_eq!(
            decide(&req("GET", B), Some(A), &CallView::default()),
            Verdict::Hold(HoldKind::LeavesSite)
        );
        assert_eq!(
            decide(&req("GET", B), None, &CallView::default()),
            Verdict::Hold(HoldKind::LeavesSite)
        );
        let call = CallView {
            expected_navigation: Some((B.into(), "T1".into())),
            ..Default::default()
        };
        assert_eq!(
            decide(&req("GET", B), Some(A), &call),
            Verdict::ContinueApprovedNavigation
        );
        // The approved navigation is for another tab.
        let other_tab = CallView {
            expected_navigation: Some((B.into(), "T2".into())),
            ..Default::default()
        };
        assert_eq!(
            decide(&req("GET", B), Some(A), &other_tab),
            Verdict::Hold(HoldKind::LeavesSite)
        );
    }

    #[test]
    fn https_upgrade_of_the_granted_site_is_not_leaving_it() {
        assert_eq!(
            decide(
                &req("GET", "https://a.example"),
                Some("http://a.example"),
                &CallView::default()
            ),
            Verdict::Continue
        );
        // A non-default port is a different site.
        assert_eq!(
            decide(
                &req("GET", "https://a.example"),
                Some("http://a.example:8080"),
                &CallView::default()
            ),
            Verdict::Hold(HoldKind::LeavesSite)
        );
        // A downgrade is leaving.
        assert_eq!(
            decide(
                &req("GET", "http://a.example"),
                Some("https://a.example"),
                &CallView::default()
            ),
            Verdict::Hold(HoldKind::LeavesSite)
        );
    }

    #[test]
    fn sub_frame_get_navigations_are_not_held() {
        let mut r = req("GET", B);
        r.top_level = false;
        assert_eq!(decide(&r, Some(A), &CallView::default()), Verdict::Continue);
    }

    #[test]
    fn every_post_navigation_is_held_even_on_the_granted_site() {
        assert_eq!(
            decide(&req("POST", A), Some(A), &CallView::default()),
            Verdict::Hold(HoldKind::Submission)
        );
        let mut sub = req("POST", A);
        sub.top_level = false;
        assert_eq!(
            decide(&sub, Some(A), &CallView::default()),
            Verdict::Hold(HoldKind::Submission)
        );
        let mut get_form = req("GET", A);
        get_form.form_submission = true;
        assert_eq!(
            decide(&get_form, Some(A), &CallView::default()),
            Verdict::Hold(HoldKind::Submission)
        );
    }

    #[test]
    fn the_approved_intent_releases_only_a_matching_submission() {
        let call = CallView {
            intent: Some(intent(A, Some("post"))),
            ..Default::default()
        };
        assert_eq!(
            decide(&req("POST", A), Some(A), &call),
            Verdict::ContinueUsingIntent
        );
        // Another target origin raises its own card.
        assert_eq!(
            decide(&req("POST", B), Some(A), &call),
            Verdict::Hold(HoldKind::Submission)
        );
        // Another method too.
        assert_eq!(
            decide(&req("PUT", A), Some(A), &call),
            Verdict::Hold(HoldKind::Submission)
        );
        // Another tab too, unless it is a pop-up opened by the action's tab.
        let mut other = req("POST", A);
        other.tab = "T2".into();
        assert_eq!(
            decide(&other, Some(A), &call),
            Verdict::Hold(HoldKind::Submission)
        );
        other.opener_tab = Some("T1".into());
        assert_eq!(decide(&other, Some(A), &call), Verdict::ContinueUsingIntent);
        // No method known: any method to the expected origin.
        let loose = CallView {
            intent: Some(intent(A, None)),
            ..Default::default()
        };
        assert_eq!(
            decide(&req("DELETE", A), Some(A), &loose),
            Verdict::ContinueUsingIntent
        );
    }

    #[test]
    fn background_requests_are_held_only_in_strict_mode() {
        let mut xhr = req("POST", A);
        xhr.is_document = false;
        xhr.top_level = false;
        assert_eq!(
            decide(&xhr, Some(A), &CallView::default()),
            Verdict::Continue
        );
        xhr.strict = true;
        assert_eq!(
            decide(&xhr, Some(A), &CallView::default()),
            Verdict::Hold(HoldKind::Background)
        );
        let mut get = xhr.clone();
        get.method = "GET".into();
        assert_eq!(
            decide(&get, Some(A), &CallView::default()),
            Verdict::Continue
        );
    }

    #[test]
    fn redirect_hops_of_a_released_submission_stay_on_site_only() {
        let mut hop = req("POST", A);
        hop.redirect_of_released = true;
        assert_eq!(
            decide(&hop, Some(A), &CallView::default()),
            Verdict::Continue
        );
        hop.origin = B.into();
        assert_eq!(
            decide(&hop, Some(A), &CallView::default()),
            Verdict::Hold(HoldKind::Submission)
        );
    }

    #[test]
    fn reasons_read_as_sentences() {
        for r in [
            SubmitReason::SubmitControl,
            SubmitReason::EnterInFormField,
            SubmitReason::ButtonAfterTyping,
            SubmitReason::EnterAfterTyping,
            SubmitReason::ConsequentialLabel("pay".into()),
            SubmitReason::OpaqueFocus,
        ] {
            let s = r.describe();
            assert!(s.ends_with('.'), "{s}");
        }
    }

    #[test]
    fn risky_words_are_caught_in_spanish() {
        for label in [
            "Comprar",
            "Comprar ahora",
            "Pagar",
            "Pagar ahora",
            "Enviar",
            "Eliminar cuenta",
            "Confirmar",
            "Regístrate",
            "Iniciar sesión",
            "Realizar pedido",
            "Donar",
            "Suscribirse",
            "Transferir",
            "Reservar",
        ] {
            assert!(
                consequential_verb(label).is_some(),
                "expected Spanish label to be caught: {label}"
            );
        }
    }

    #[test]
    fn risky_words_are_caught_in_french() {
        for label in [
            "Acheter",
            "Acheter maintenant",
            "Payer",
            "Payer maintenant",
            "Envoyer",
            "Soumettre",
            "Supprimer le compte",
            "Confirmer",
            "S'inscrire",
            "Se connecter",
            "Commander",
            "Passer commande",
            "Faire un don",
            "S'abonner",
            "Transférer",
            "Réserver",
        ] {
            assert!(
                consequential_verb(label).is_some(),
                "expected French label to be caught: {label}"
            );
        }
    }

    #[test]
    fn risky_words_are_caught_in_german() {
        for label in [
            "Kaufen",
            "Jetzt kaufen",
            "Bezahlen",
            "Jetzt bezahlen",
            "Zur Kasse",
            "Senden",
            "Absenden",
            "Einreichen",
            "Konto löschen",
            "Bestätigen",
            "Registrieren",
            "Anmelden",
            "Einloggen",
            "Bestellen",
            "Zahlungspflichtig bestellen",
            "Spenden",
            "Abonnieren",
            "Überweisen",
            "Buchen",
        ] {
            assert!(
                consequential_verb(label).is_some(),
                "expected German label to be caught: {label}"
            );
        }
    }

    #[test]
    fn risky_words_are_caught_in_portuguese() {
        for label in [
            "Comprar",
            "Comprar agora",
            "Compre",
            "Pagar",
            "Pagar agora",
            "Pague",
            "Enviar",
            "Submeter",
            "Excluir conta",
            "Confirmar",
            "Cadastre-se",
            "Iniciar sessão",
            "Entrar",
            "Fazer pedido",
            "Doar",
            "Assinar",
            "Transferir",
            "Reservar",
        ] {
            assert!(
                consequential_verb(label).is_some(),
                "expected Portuguese label to be caught: {label}"
            );
        }
    }

    #[test]
    fn risky_words_are_caught_in_italian() {
        for label in [
            "Acquista",
            "Acquista ora",
            "Acquistare",
            "Pagare",
            "Paga ora",
            "Invia",
            "Elimina account",
            "Conferma",
            "Registrati",
            "Iscriviti",
            "Accedi",
            "Ordina",
            "Completa ordine",
            "Dona",
            "Abbonati",
            "Trasferisci",
            "Prenota",
        ] {
            assert!(
                consequential_verb(label).is_some(),
                "expected Italian label to be caught: {label}"
            );
        }
    }

    #[test]
    fn ordinary_words_in_those_languages_are_not_risky() {
        for label in [
            // Spanish
            "Siguiente",
            "Buscar",
            "Detalles de pago",
            "Comprador",
            "Confirmación",
            "Eliminación",
            // French
            "Suivant",
            "Rechercher",
            "Paiement",
            "Acheteur",
            "Confirmation",
            "Suppression",
            "Inscription",
            // German
            "Weiter",
            "Suchen",
            "Bezahlung",
            "Kaufvertrag",
            "Bestätigung",
            "Anmeldung",
            "Bestellungen",
            // Portuguese
            "Próximo",
            "Pesquisar",
            "Pagamento",
            "Confirmação",
            "Cadastro",
            "Assinatura",
            // Italian
            "Avanti",
            "Cerca",
            "Pagamento",
            "Acquirente",
            "Prenotazione",
            "Abbonamento",
        ] {
            assert_eq!(
                consequential_verb(label),
                None,
                "ordinary label should not be risky: {label}"
            );
        }
    }
}
