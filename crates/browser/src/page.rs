//! What the tools do to a page: read it, find elements, click, type, press keys, take
//! screenshots, navigate (ARCHITECTURE.md 9.3). Element work runs in an isolated world,
//! so the page's own scripts cannot see or change it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::intent::ElementInfo;
use crate::keys::KeyPress;
use crate::netpolicy;
use crate::session::{Browser, CMD, RefTarget, Wait, isolated_world, resolve_node};
use crate::snapshot::{self, Rect, RenderContext};

/// Said when a tool is aimed at a frame whose renderer died.
const FRAME_IS_DEAD: &str = "That embedded frame crashed. Navigate again to reload the page.";

/// Embedded frames read for one snapshot or search, at most.
const MAX_FRAMES: usize = 10;

/// Walking a page as it is shown, web components included: `up` goes from a node to the slot
/// that shows it, else its parent, else the element whose shadow root holds it (`closest` and
/// `contains` stop at a shadow root). `isControl` tells what a click acts on, `pressed` which
/// control a click on an element presses. Everything is read through the prototypes, because
/// a form's named controls shadow its own properties (`<input name="parentElement">`).
///
/// The function around it takes `...roots`: the closed shadow roots around and inside the
/// element, which scripts cannot find by themselves ([`Browser::closed_roots`]).
macro_rules! composed_tree_js {
    () => {
        r#"
  // A hit on what `::before` or `::after` draws is a hit on its element.
  const real = (n) => typeof CSSPseudoElement === 'function' && n instanceof CSSPseudoElement ? n.element : n;
  const it = real(this);
  const nodeType = (n) => Reflect.get(Node.prototype, 'nodeType', n);
  const isText = (n) => nodeType(n) === 3 || nodeType(n) === 4;
  const parentOf = (n) => Reflect.get(Node.prototype, 'parentElement', n);
  const childrenOf = (n) => Reflect.get(Node.prototype, 'childNodes', n);
  const closed = new Map(roots.map((r) => [r.host, r]));
  const shadowOf = (n) => Reflect.get(Element.prototype, 'shadowRoot', n) || closed.get(n) || null;
  const up = (n) => {
    const slottable = isText(n) ? Text : nodeType(n) === 1 ? Element : null;
    let slot = slottable && Reflect.get(slottable.prototype, 'assignedSlot', n);
    const root = !slot && closed.get(parentOf(n));
    if (root) slot = [...root.querySelectorAll('slot')].find((s) => s.assignedNodes().includes(n));
    if (slot || parentOf(n)) return slot || parentOf(n);
    const top = Node.prototype.getRootNode.call(n);
    return (nodeType(top) === 11 && top.host) || null;
  };
  // A label without a field of its own presses nothing.
  const isControl = (n) => nodeType(n) === 1 && !(n.localName === 'label' && !n.control) && Element.prototype.matches.call(n, 'button, input, select, textarea, a[href], label, summary, [role=button], [role=link], [role=menuitem], [role=menuitemcheckbox], [role=menuitemradio], [role=tab], [role=option], [role=checkbox], [role=radio], [role=switch], [contenteditable=""], [contenteditable=true]');
  // A hit test names the element whose text was hit. When that text is shown inside a
  // button of the element's own shadow root, the button is what a click there presses.
  const pressed = (me) => {
    for (const t of nodeType(me) === 1 ? childrenOf(me) : []) {
      if (!isText(t) || !t.data.trim()) continue;
      for (let n = up(t); n && n !== me; n = up(n)) if (isControl(n)) return n;
    }
    for (let n = me; n; n = up(n)) if (isControl(n)) return n;
    return null;
  };
  // The form's default button (its first submit control, in tree order): Enter in one of
  // the form's fields presses it.
  const formOf = (e) => e.form || e.closest('form');
  const defaultButton = (form) => {
    const controls = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, 'elements').get.call(form);
    for (let i = 0; i < controls.length && i < 2000; i++) {
      const b = controls[i];
      const bTag = b.tagName.toLowerCase();
      const bType = String(b.type || '').toLowerCase();
      const isSubmit = (bTag === 'button' && (bType === '' || bType === 'submit')) || (bTag === 'input' && (bType === 'submit' || bType === 'image'));
      if (isSubmit && !b.disabled) return b;
    }
    return null;
  };
"#
    };
}

/// The elements around and inside an element that may hold a closed shadow root which changes
/// what a click on it presses, or what the pressed control says: `p…` are asked about
/// themselves, `d…` about everything inside them too. Only the kinds of element that can hold
/// a shadow root are named.
const HOSTS_JS: &str = concat!(
    "function(...roots) {",
    composed_tree_js!(),
    r#"
  const kinds = ['article', 'aside', 'blockquote', 'body', 'div', 'footer', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'main', 'nav', 'p', 'section', 'span'];
  const may = (n) => !!n && nodeType(n) === 1 && !shadowOf(n) && (n.localName.includes('-') || kinds.includes(n.localName));
  const around = new Set(), inside = new Set();
  const walk = (n, end) => {
    for (; n && n !== end; n = up(n)) {
      if (isControl(n)) return;
      if (may(parentOf(n))) around.add(parentOf(n));
    }
  };
  if (may(it)) around.add(it);
  for (const t of nodeType(it) === 1 ? childrenOf(it) : []) if (isText(t) && t.data.trim()) walk(up(t), it);
  walk(it, null);
  let at = pressed(it);
  if (at && at.localName === 'label') at = at.control;
  const form = at && formOf(at);
  for (const e of [at, form && defaultButton(form)]) if (e && (e.firstElementChild || shadowOf(e) || may(e))) inside.add(e);
  const out = {};
  let i = 0;
  for (const e of around) out['p' + i++] = e;
  for (const e of inside) out['d' + i++] = e;
  return out;
}"#
);

/// The element that has the focus in the document or shadow root it is called on, through open
/// shadow roots and the frames this world can read. A frame it cannot read is returned itself.
const FOCUSED_JS: &str = r#"function() {
  let a = this.activeElement;
  for (let depth = 0; a && depth < 10; depth++) {
    if (a.shadowRoot && a.shadowRoot.activeElement) { a = a.shadowRoot.activeElement; continue; }
    if (a.tagName === 'IFRAME' || a.tagName === 'FRAME') {
      let d = null;
      try { d = a.contentDocument; } catch (e) {}
      if (d && d.activeElement && d.activeElement !== d.body) { a = d.activeElement; continue; }
      if (!d) return a;
      return null;
    }
    break;
  }
  return !a || a === a.ownerDocument.body || a === a.ownerDocument.documentElement ? null : a;
}"#;

/// What the tool learns about an element, run on the element in an isolated world. Form
/// properties are read through the prototypes, because a form's named controls shadow its
/// own properties (`<input name="action">` would replace `form.action`).
const ELEMENT_INFO_JS: &str = concat!(
    "function(...roots) {",
    composed_tree_js!(),
    r#"
  let el = nodeType(it) === 1 ? it : (parentOf(it) || up(it));
  if (!el) return null;
  el = pressed(it) || el;
  if (el.tagName === 'LABEL' && el.control) el = el.control;
  const attr = (e, n) => Element.prototype.getAttribute.call(e, n);
  const tag = el.tagName.toLowerCase();
  // Buttons and inputs: the type the browser acts on (a missing or unknown button type is
  // "submit", an unknown input type is "text"), not the attribute as written.
  const typeOf = (e) => (['button', 'input'].includes(e.localName) ? String(e.type || '') : (attr(e, 'type') || '')).toLowerCase();
  const type = typeOf(el);
  const role = (attr(el, 'role') || '').toLowerCase();
  const form = formOf(el);
  const isInput = tag === 'input';
  const submit = !!form && ((tag === 'button' && (type === '' || type === 'submit')) || (isInput && (type === 'submit' || type === 'image')));
  const isButton = (e) => ['button', 'summary'].includes(e.localName) || (e.localName === 'input' && ['button', 'submit', 'reset', 'image'].includes(typeOf(e))) || ['button', 'menuitem', 'menuitemcheckbox', 'menuitemradio'].includes((attr(e, 'role') || '').toLowerCase());
  // A button's value is its label. What any other input holds is not: it may be a password.
  const valueIsShown = (e) => e.localName === 'input' && isButton(e) && typeOf(e) !== 'password';
  // A component that is a control itself gets the click its inner control gets.
  const outer = el !== it && isControl(it) && it.localName !== 'label' ? it : null;
  const buttonLike = isButton(el) || (!!outer && isButton(outer));
  const textTypes = ['', 'text', 'email', 'password', 'search', 'tel', 'url', 'number', 'date', 'datetime-local', 'month', 'week', 'time'];
  const editable = (isInput && textTypes.includes(type)) || tag === 'textarea' || el.isContentEditable;
  let method = null, action = null;
  if (form) {
    const fp = HTMLFormElement.prototype;
    const get = (n) => Object.getOwnPropertyDescriptor(fp, n).get.call(form);
    method = get('method');
    action = get('action');
    if (submit && el.hasAttribute('formmethod')) method = el.formMethod;
    if (submit && el.hasAttribute('formaction')) action = el.formAction;
  }
  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const text = (s) => clean(s).slice(0, 160);
  // The words `::before` or `::after` adds.
  const added = (n, which) => {
    const style = getComputedStyle(n, which);
    if (style.display === 'none' || style.visibility !== 'visible') return '';
    return [...style.content.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]).join('');
  };
  // The text `e` shows, read from the shown tree. Blocks and line breaks part words; with
  // `apart`, so does everything that may stand off from what is before it (inline blocks,
  // margins). `names` collects what stands for pictures, and other names given inside.
  const read = (e, apart, names) => {
    let left = 4000;
    const walk = (n, depth, visible) => {
      if (isText(n)) return visible ? n.data : '';
      if (nodeType(n) !== 1 || depth > 60 || left-- <= 0) return '';
      if (n.localName === 'br') return ' ';
      if (n.localName === 'title') { names.push(n.textContent); return ''; }
      if (['textarea', 'select'].includes(n.localName)) return '';
      const style = getComputedStyle(n);
      const display = style.display;
      if (display === 'none') return '';
      if (n !== e) names.push(attr(n, 'aria-label'), attr(n, 'title'), attr(n, 'alt'));
      visible = style.visibility === 'visible';
      const slotted = n.localName === 'slot' ? n.assignedNodes() : [];
      let s = added(n, '::before');
      if (visible && valueIsShown(n)) s += n.value;
      for (const c of shadowOf(n) ? childrenOf(shadowOf(n)) : slotted.length ? slotted : childrenOf(n)) s += walk(c, depth + 1, visible);
      s += added(n, '::after');
      const joined = display === 'contents' || (apart
        ? display === 'inline' && !['marginLeft', 'marginRight', 'paddingLeft', 'paddingRight'].some((k) => parseFloat(style[k]))
        : display.startsWith('inline'));
      return joined ? s : ' ' + s + ' ';
    };
    return clean(walk(e, 0, true));
  };
  // `innerText` leaves out what shadow roots and slots show, so where there are any the
  // shown tree is read instead.
  const shownText = (e) => {
    const inside = e.querySelectorAll('*');
    let mixed = !!shadowOf(e);
    for (let i = 0; !mixed && i < inside.length && i < 2000; i++) mixed = !!shadowOf(inside[i]) || inside[i].localName === 'slot';
    return (mixed && text(read(e, false, []))) || text(e.innerText);
  };
  // Everything a control says, however its words are told apart and wherever they come from:
  // the label is one of these, and what a person reads may be another.
  const says = (e, host) => {
    const names = [];
    const own = [e, host].flatMap((n) => n ? [attr(n, 'aria-label'), attr(n, 'title'), attr(n, 'alt')] : []);
    if (valueIsShown(e)) own.push(e.value);
    const ids = (attr(e, 'aria-labelledby') || '').split(/\s+/).filter(Boolean);
    const top = e.getRootNode();
    if (top.getElementById) own.push(ids.map((i) => (top.getElementById(i) || {}).textContent || '').join(' '));
    for (const l of (isButton(e) && e.labels) || []) own.push(l.innerText);
    const all = [read(e, true, names), read(e, false, []), e.innerText, ...own, names.filter(Boolean).join(' | ')];
    return [...new Set(all.map((s) => clean(s).slice(0, 2000)))].filter(Boolean);
  };
  const valueIsLabel = valueIsShown(el);
  const inputLabel = valueIsLabel ? text(el.value) : isInput ? text(el.labels && el.labels[0] && el.labels[0].innerText) || text(el.placeholder) : '';
  const label = text(attr(el, 'aria-label')) || inputLabel || shownText(el) || text(attr(el, 'title')) || text(attr(el, 'alt')) || (isInput && !valueIsLabel ? text(attr(el, 'name')) : '') || text(el.textContent);
  const b = form && defaultButton(form);
  const submitLabel = b ? text(attr(b, 'aria-label')) || (b.localName === 'input' ? text(b.value) : '') || shownText(b) || text(attr(b, 'title')) || text(attr(b, 'alt')) || text(b.textContent) : '';
  const isLink = (e) => e.localName === 'a' && e.hasAttribute('href');
  const link = isLink(el) ? el : outer && isLink(outer) ? outer : null;
  // An SVG link's `href` is an object.
  let href = null;
  if (link) {
    href = link.href;
    if (typeof href !== 'string') {
      try { href = new URL(attr(link, 'href'), document.baseURI).href; } catch (e) { href = null; }
    }
  }
  return {
    tag, inputType: type, role, label, formSubmitLabel: submitLabel,
    says: buttonLike || submit || link ? says(el, outer) : [], formSubmitSays: b ? says(b, null) : [],
    isSubmitControl: submit, inForm: !!form, formMethod: method, formAction: action,
    isButtonLike: buttonLike, isEditable: editable,
    isLink: !!link, href,
    // Not `aria-disabled`: that only says so, and a click still works.
    disabled: Element.prototype.matches.call(el, ':disabled'),
    checked: (type === 'checkbox' || type === 'radio') ? !!el.checked : null
  };
}"#
);

/// Whether a click that hits `h` presses this element: `h` is inside it as shown (through
/// slots and shadow roots), its text is shown inside it, or it is in the element's label. A
/// control of a shadow root between the two is what the click would press instead, so an
/// element that is no control itself does not count then.
const HIT_IS_ELEMENT_JS: &str = concat!(
    "function(h, ...roots) {",
    composed_tree_js!(),
    r#"
  h = real(h);
  const me = nodeType(it) === 1 ? it : (parentOf(it) || up(it));
  if (!me) return false;
  if (me === h || me.contains(h)) return true;
  const label = nodeType(h) === 1 ? h.closest('label') : null;
  if (label && label.control === me) return true;
  for (let n = h; n; n = up(n)) {
    if (n === me) return true;
    if (isControl(n) && !isControl(me)) return false;
  }
  // The hit test names the element that holds a text, also when a slot shows that text in
  // here. Asked from the slot, so closed shadow roots are covered too.
  for (const slot of me.querySelectorAll('slot')) {
    let inner = slot;
    while (inner && inner !== me && !isControl(inner)) inner = parentOf(inner);
    if (inner !== me && !isControl(me)) continue;
    for (const n of slot.assignedNodes({flatten: true})) {
      if (isText(n) ? parentOf(n) === h : isControl(me) && (n === h || n.contains(h))) return true;
    }
  }
  return false;
}"#
);

/// Puts a date or time field's value in, since such fields take no inserted text. Returns
/// null for any other element, "ok", "locked", or the field's type when the browser refused
/// the value (what the field held is then put back).
const SET_DATE_JS: &str = r#"function(v, clear) {
  if (this.nodeType !== 1 || this.localName !== 'input' || !['date', 'time', 'month', 'week', 'datetime-local'].includes(this.type)) return null;
  if (v === '' && !clear) return 'ok';
  if (this.readOnly || this.matches(':disabled')) return 'locked';
  const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
  const before = value.get.call(this);
  value.set.call(this, v.trim());
  if (v !== '' && value.get.call(this) === '') {
    value.set.call(this, before);
    return this.type;
  }
  for (const kind of ['input', 'change']) this.dispatchEvent(new Event(kind, {bubbles: true, composed: true}));
  return 'ok';
}"#;

/// The part of the focus script that finds the focused element, through shadow roots.
macro_rules! focused_js {
    () => {
        "let a = document.activeElement; while (a && a.shadowRoot && a.shadowRoot.activeElement) a = a.shadowRoot.activeElement; const me = this.nodeType === 1 ? this : this.parentElement; const has = a === me || !!(me && me.contains(a));"
    };
}

/// How a date or time field of `input_type` is written.
fn date_format(input_type: &str) -> &'static str {
    match input_type {
        "date" => "YYYY-MM-DD, for example 2027-01-15",
        "time" => "HH:MM (24 hours), for example 14:30",
        "month" => "YYYY-MM, for example 2027-01",
        "week" => "YYYY-Www, for example 2027-W03",
        _ => "YYYY-MM-DDTHH:MM, for example 2027-01-15T14:30",
    }
}

/// Said when a page has more embedded frames than are read.
fn unread_frames_note(frames: usize) -> String {
    match frames.saturating_sub(MAX_FRAMES) {
        0 => String::new(),
        n => format!(
            "[{n} more embedded frame(s) on this page were not read; use browser_screenshot to see what they show]\n"
        ),
    }
}

/// What `browser_find` answers: the lines that fit, and how many matches are not among them.
fn found_text(
    lines: &[String],
    total: usize,
    url: &str,
    query: &str,
    frames_note: &str,
    budget: usize,
) -> String {
    let (body, _) = snapshot::fit_lines(lines, budget.saturating_sub(200 + frames_note.len()));
    let mut out = format!(
        "{total} element(s) on {} match \"{}\":\n{body}",
        snapshot::clean_text(url, 200),
        snapshot::clean_text(query, 100)
    );
    let more = total.saturating_sub(body.lines().count());
    if more > 0 {
        out.push_str(&format!(
            "[{more} more not listed; use more specific words]\n"
        ));
    }
    out.push_str(frames_note);
    out
}

/// Divides screenshot (device) pixels by the device pixel ratio to get CSS pixels.
pub fn device_to_css(x: f64, y: f64, dpr: f64) -> (f64, f64) {
    let dpr = if dpr.is_finite() && dpr > 0.0 {
        dpr
    } else {
        1.0
    };
    (x / dpr, y / dpr)
}

/// The centre of the first quad (8 numbers, CSS pixels) that has a real area.
pub fn quad_center(quads: &[Vec<f64>]) -> Option<(f64, f64)> {
    quads.iter().find_map(|q| {
        if q.len() < 8 {
            return None;
        }
        let xs = [q[0], q[2], q[4], q[6]];
        let ys = [q[1], q[3], q[5], q[7]];
        // Shoelace area.
        let area = 0.5
            * ((xs[0] * ys[1] - xs[1] * ys[0])
                + (xs[1] * ys[2] - xs[2] * ys[1])
                + (xs[2] * ys[3] - xs[3] * ys[2])
                + (xs[3] * ys[0] - xs[0] * ys[3]))
                .abs();
        (area >= 1.0).then(|| (xs.iter().sum::<f64>() / 4.0, ys.iter().sum::<f64>() / 4.0))
    })
}

/// The bounding box of one quad (8 numbers, CSS pixels).
pub fn quad_bounds(q: &[f64]) -> Option<Rect> {
    if q.len() < 8 {
        return None;
    }
    let xs = [q[0], q[2], q[4], q[6]];
    let ys = [q[1], q[3], q[5], q[7]];
    let min = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
    let max = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let (x, y) = (min(xs), min(ys));
    Some(Rect {
        x,
        y,
        w: max(xs) - x,
        h: max(ys) - y,
    })
}

/// Width and height from a base64 PNG's header.
pub fn png_size(b64: &str) -> Option<(u32, u32)> {
    use base64::Engine;
    let head: String = b64.chars().take(44).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(head.as_bytes())
        .ok()?;
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}

fn cdp_err(e: crate::cdp::CdpError) -> String {
    match e {
        crate::cdp::CdpError::Closed => {
            "The browser closed. Call browser_navigate to open it again.".into()
        }
        other => other.to_string(),
    }
}

/// The backend id of the closed shadow root `node` (from `DOM.describeNode`) itself holds.
fn own_closed_root(node: &Value) -> Option<i64> {
    node.get("shadowRoots")?
        .as_array()?
        .iter()
        .find(|r| r["shadowRootType"] == "closed")?
        .get("backendNodeId")?
        .as_i64()
}

/// The closed shadow roots of `node` and of everything described inside it, outermost first.
fn closed_roots_in(node: &Value) -> Vec<i64> {
    let mut found = Vec::new();
    let mut rest = vec![node];
    while let Some(n) = rest.pop() {
        found.extend(own_closed_root(n));
        for list in ["children", "shadowRoots"] {
            rest.extend(n.get(list).and_then(Value::as_array).into_iter().flatten());
        }
    }
    found
}

/// The focused element and the frame that holds it.
#[derive(Debug, Clone)]
pub(crate) struct Focus {
    pub info: ElementInfo,
    /// Session of the frame holding the focused element.
    pub session: String,
    /// That frame's id (the tab id for the main frame).
    pub frame: String,
}

/// Where the main frame of a tab is.
#[derive(Debug, Clone)]
pub(crate) struct TabInfo {
    pub session: String,
    pub url: String,
}

impl Browser {
    pub(crate) fn tab_info(&self, tab: &str) -> Result<TabInfo, String> {
        let s = self.lock();
        let t = s
            .tab(tab)
            .ok_or("That browser tab was closed. Take a new snapshot.")?;
        if t.crashed {
            return Err("The page crashed. Navigate again to reload it.".into());
        }
        if t.refused_address.is_some() {
            return Err(crate::server::REFUSED_ADDRESS.into());
        }
        let url = s.main_frame(tab).map(|f| f.url.clone()).unwrap_or_default();
        Ok(TabInfo {
            session: t.session.clone(),
            url,
        })
    }

    /// The session of a tab's main frame, crashed or not: navigating is what reloads a
    /// crashed tab, so navigation must not be refused for it.
    pub(crate) fn tab_session(&self, tab: &str) -> Result<String, String> {
        self.lock()
            .tab(tab)
            .map(|t| t.session.clone())
            .ok_or_else(|| "That browser tab was closed. Take a new snapshot.".into())
    }

    /// The frame's address and origin as the page itself reports them right now (13.3:
    /// each read, click and type is checked against the frame's actual origin).
    pub(crate) async fn actual_origin(
        &self,
        session: &str,
        frame_id: &str,
    ) -> Result<(String, String), String> {
        // A renderer that died answers nothing; do not wait for it.
        if self.lock().frame_crashed(frame_id) {
            return Err(FRAME_IS_DEAD.into());
        }
        let ctx = isolated_world(&self.cdp, session, frame_id)
            .await
            .map_err(|e| format!("could not read the frame's address ({})", cdp_err(e)))?;
        let r = self
            .cdp
            .call(
                "Runtime.evaluate",
                json!({"expression": "[location.href, self.origin]", "contextId": ctx, "returnByValue": true}),
                Some(session),
                CMD,
            )
            .await
            .map_err(cdp_err)?;
        let v = r.pointer("/result/value").cloned().unwrap_or(Value::Null);
        let href = v.get(0).and_then(Value::as_str).unwrap_or("").to_string();
        let self_origin = v.get(1).and_then(Value::as_str).unwrap_or("null");
        let mut origin = netpolicy::origin_of_str(&href);
        if origin == "null" {
            origin = netpolicy::origin_of_str(self_origin);
        }
        Ok((href, origin))
    }

    /// The isolated world of the element's frame, and the element in it.
    async fn object_of(&self, target: &RefTarget) -> Result<(i64, String), String> {
        let ctx = isolated_world(&self.cdp, &target.session, &target.frame_id)
            .await
            .map_err(|e| format!("the element's frame is gone ({})", cdp_err(e)))?;
        let object = resolve_node(&self.cdp, &target.session, target.backend, ctx)
            .await
            .map_err(|_| {
                "That element is no longer on the page. Take a new snapshot.".to_string()
            })?;
        Ok((ctx, object))
    }

    async fn call_on(
        &self,
        target: &RefTarget,
        function: &str,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        let (_, object) = self.object_of(target).await?;
        let r = self
            .call_object(&target.session, &object, function, args, true)
            .await?;
        Ok(r.get("value").cloned().unwrap_or(Value::Null))
    }

    /// Calls `function` on `object` and returns the result as the protocol describes it: with
    /// its `value`, or without `by_value` with its `objectId`.
    async fn call_object(
        &self,
        session: &str,
        object: &str,
        function: &str,
        args: Vec<Value>,
        by_value: bool,
    ) -> Result<Value, String> {
        let r = self
            .cdp
            .call(
                "Runtime.callFunctionOn",
                json!({"objectId": object, "functionDeclaration": function, "arguments": args, "returnByValue": by_value}),
                Some(session),
                CMD,
            )
            .await
            .map_err(cdp_err)?;
        if let Some(ex) = r.get("exceptionDetails") {
            let text = ex
                .pointer("/exception/description")
                .or_else(|| ex.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("script error");
            return Err(format!("could not inspect the element ({text})"));
        }
        Ok(r.get("result").cloned().unwrap_or(Value::Null))
    }

    /// The closed shadow roots around and inside the element `object` that decide which
    /// control a click on it presses and what that control says. A click goes through them,
    /// but scripts cannot find them; the browser's inspector can.
    async fn closed_roots(
        &self,
        session: &str,
        ctx: i64,
        object: &str,
    ) -> Result<Vec<Value>, String> {
        let mut roots: Vec<Value> = Vec::new();
        let mut seen: Vec<i64> = Vec::new();
        // Each root found may show the element inside a further component.
        for _ in 0..20 {
            let hosts = self
                .call_object(session, object, HOSTS_JS, roots.clone(), false)
                .await?;
            let hosts = self
                .cdp
                .call(
                    "Runtime.getProperties",
                    json!({"objectId": hosts.get("objectId"), "ownProperties": true}),
                    Some(session),
                    CMD,
                )
                .await
                .map_err(cdp_err)?;
            let before = seen.len();
            for host in hosts
                .get("result")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(id) = host.pointer("/value/objectId") else {
                    continue;
                };
                let within = host
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|n| n.starts_with('d'));
                let node = self
                    .cdp
                    .call(
                        "DOM.describeNode",
                        json!({"objectId": id, "depth": if within { 40 } else { 0 }, "pierce": within}),
                        Some(session),
                        CMD,
                    )
                    .await
                    .map_err(cdp_err)?;
                for backend in closed_roots_in(&node["node"]) {
                    if seen.contains(&backend) {
                        continue;
                    }
                    let root = resolve_node(&self.cdp, session, backend, ctx)
                        .await
                        .map_err(cdp_err)?;
                    seen.push(backend);
                    roots.push(json!({"objectId": root}));
                }
            }
            if seen.len() == before {
                break;
            }
        }
        Ok(roots)
    }

    /// What an element is (for D8 intent and the card).
    pub(crate) async fn element_info(
        &self,
        target: &RefTarget,
    ) -> Result<(ElementInfo, Option<bool>), String> {
        let (ctx, object) = self.object_of(target).await?;
        self.info_of(&target.session, ctx, &object).await
    }

    async fn info_of(
        &self,
        session: &str,
        ctx: i64,
        object: &str,
    ) -> Result<(ElementInfo, Option<bool>), String> {
        let roots = self.closed_roots(session, ctx, object).await?;
        let r = self
            .call_object(session, object, ELEMENT_INFO_JS, roots, true)
            .await?;
        let v = r.get("value").cloned().unwrap_or(Value::Null);
        let checked = v.get("checked").and_then(Value::as_bool);
        let info: ElementInfo = serde_json::from_value(v)
            .map_err(|_| "That element is not something the tool can act on.".to_string())?;
        Ok((info, checked))
    }

    /// The focused element of the tab and the frame that holds it, looking through shadow
    /// roots and frames, cross-site ones included (their own session is asked in turn), so
    /// a key press is judged and scoped where it lands. Focus inside a frame that cannot
    /// be looked into is marked `opaque_frame`.
    pub(crate) async fn focused_info(&self, tab: &str) -> Result<Option<Focus>, String> {
        let info = self.tab_info(tab)?;
        let mut session = info.session;
        let mut frame = tab.to_string();
        let opaque = |session: String, frame: String| Focus {
            info: ElementInfo {
                opaque_frame: true,
                ..Default::default()
            },
            session,
            frame,
        };
        'frames: for _ in 0..8 {
            let ctx = isolated_world(&self.cdp, &session, &frame)
                .await
                .map_err(cdp_err)?;
            let r = self
                .cdp
                .call(
                    "Runtime.evaluate",
                    json!({
                        "expression": format!("({FOCUSED_JS}).call(document)"),
                        "contextId": ctx,
                        "returnByValue": false,
                    }),
                    Some(&session),
                    CMD,
                )
                .await
                .map_err(cdp_err)?;
            let Some(mut object) = r
                .pointer("/result/objectId")
                .and_then(Value::as_str)
                .map(str::to_string)
            else {
                return Ok(None);
            };
            // Each closed shadow root in the way is looked into, down to what has the focus.
            for _ in 0..20 {
                let node = self
                    .cdp
                    .call(
                        "DOM.describeNode",
                        json!({"objectId": object}),
                        Some(&session),
                        CMD,
                    )
                    .await
                    .unwrap_or(Value::Null);
                let node = &node["node"];
                if node.is_null() {
                    return Ok(Some(opaque(session, frame)));
                }
                if matches!(node["nodeName"].as_str(), Some("IFRAME" | "FRAME")) {
                    // A frame whose document this world cannot read is looked into through
                    // its own session; one whose renderer died cannot be.
                    let known = node["frameId"].as_str().and_then(|c| {
                        let s = self.lock();
                        s.frames
                            .get(c)
                            .filter(|_| !s.frame_crashed(c))
                            .map(|f| (c.to_string(), f.session.clone()))
                    });
                    let Some((child, child_session)) = known else {
                        return Ok(Some(opaque(session, frame)));
                    };
                    session = child_session;
                    frame = child;
                    continue 'frames;
                }
                let mut inner = None;
                if let Some(backend) = own_closed_root(node) {
                    let Ok(root) = resolve_node(&self.cdp, &session, backend, ctx).await else {
                        return Ok(Some(opaque(session, frame)));
                    };
                    inner = self
                        .call_object(&session, &root, FOCUSED_JS, vec![], false)
                        .await?
                        .get("objectId")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
                if let Some(inner) = inner {
                    object = inner;
                    continue;
                }
                // What cannot be inspected is not known to be harmless.
                return Ok(Some(match self.info_of(&session, ctx, &object).await {
                    Ok((info, _)) => Focus {
                        info,
                        session,
                        frame,
                    },
                    Err(_) => opaque(session, frame),
                }));
            }
            break;
        }
        Ok(Some(opaque(session, frame)))
    }

    /// The element at a point in the tab's viewport (CSS pixels): what a click there
    /// reaches.
    ///
    /// `DOM.getNodeForLocation` hit-tests in document coordinates of the session's root
    /// frame, so the frame's scroll offset is added. A hit on the element that holds a
    /// frame running in another process (a cross-site iframe) continues inside that
    /// frame, so a click is judged, scoped and re-checked on the element it lands on, not
    /// on the `<iframe>` around it.
    pub(crate) async fn element_at(&self, tab: &str, x: f64, y: f64) -> Result<RefTarget, String> {
        let nothing = || "There is no element at that point of the page.".to_string();
        let info = self.tab_info(tab)?;
        let mut session = info.session;
        let mut root = tab.to_string();
        // The point in the viewport of `root`.
        let (mut vx, mut vy) = (x, y);
        for _ in 0..8 {
            let (sx, sy) = self.scroll_offset(&session, &root).await;
            let r = self
                .cdp
                .call(
                    "DOM.getNodeForLocation",
                    json!({
                        "x": (vx + sx).round() as i64,
                        "y": (vy + sy).round() as i64,
                        "includeUserAgentShadowDOM": false,
                    }),
                    Some(&session),
                    CMD,
                )
                .await
                .map_err(|_| nothing())?;
            let backend = r
                .get("backendNodeId")
                .and_then(Value::as_i64)
                .ok_or_else(nothing)?;
            let frame_id = r
                .get("frameId")
                .and_then(Value::as_str)
                .unwrap_or(&root)
                .to_string();
            let hit = RefTarget {
                session: session.clone(),
                frame_id,
                backend,
            };
            let Some((child, child_session)) = self.remote_frame_of(&hit).await else {
                return Ok(hit);
            };
            let content = self.content_box(&hit).await?;
            if !content.contains(vx, vy) {
                // The frame element's border or padding: the click stays outside the frame.
                return Ok(hit);
            }
            if self.lock().frame_crashed(&child) {
                return Err(FRAME_IS_DEAD.into());
            }
            vx -= content.x;
            vy -= content.y;
            session = child_session;
            root = child;
        }
        Err(nothing())
    }

    /// The frame scroll offset of `frame` (CSS pixels), 0 when it cannot be read.
    async fn scroll_offset(&self, session: &str, frame: &str) -> (f64, f64) {
        let Ok(ctx) = isolated_world(&self.cdp, session, frame).await else {
            return (0.0, 0.0);
        };
        let v = self
            .cdp
            .call(
                "Runtime.evaluate",
                json!({"expression": "[scrollX, scrollY]", "contextId": ctx, "returnByValue": true}),
                Some(session),
                CMD,
            )
            .await
            .ok()
            .and_then(|r| r.pointer("/result/value").cloned())
            .unwrap_or(Value::Null);
        let n = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(0.0);
        (n(0), n(1))
    }

    /// If `owner` is the element of a frame that runs in another session (process), that
    /// frame's id and session.
    async fn remote_frame_of(&self, owner: &RefTarget) -> Option<(String, String)> {
        let node = self
            .cdp
            .call(
                "DOM.describeNode",
                json!({"backendNodeId": owner.backend}),
                Some(&owner.session),
                CMD,
            )
            .await
            .ok()?;
        let child = node.pointer("/node/frameId").and_then(Value::as_str)?;
        let s = self.lock();
        let frame = s.frames.get(child)?;
        (frame.session != owner.session).then(|| (child.to_string(), frame.session.clone()))
    }

    /// A frame element's content box, in the viewport of the session's root frame.
    async fn content_box(&self, owner: &RefTarget) -> Result<Rect, String> {
        let model = self
            .cdp
            .call(
                "DOM.getBoxModel",
                json!({"backendNodeId": owner.backend}),
                Some(&owner.session),
                CMD,
            )
            .await
            .map_err(cdp_err)?;
        let content: Vec<f64> = model
            .pointer("/model/content")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        quad_bounds(&content).ok_or_else(|| "could not find the frame on the page".into())
    }

    /// The device pixel ratio of the tab's main frame.
    pub(crate) async fn device_pixel_ratio(&self, tab: &str) -> f64 {
        let Ok(info) = self.tab_info(tab) else {
            return 1.0;
        };
        let Ok(ctx) = isolated_world(&self.cdp, &info.session, tab).await else {
            return 1.0;
        };
        self.cdp
            .call(
                "Runtime.evaluate",
                json!({"expression": "window.devicePixelRatio", "contextId": ctx, "returnByValue": true}),
                Some(&info.session),
                CMD,
            )
            .await
            .ok()
            .and_then(|r| r.pointer("/result/value").and_then(Value::as_f64))
            .unwrap_or(1.0)
    }

    // ----- reading -----------------------------------------------------------------------

    async fn ax_tree(
        &self,
        session: &str,
        frame_id: Option<&str>,
    ) -> Result<Vec<snapshot::AxNode>, String> {
        let params = match frame_id {
            Some(f) => json!({"frameId": f}),
            None => json!({}),
        };
        let r = self
            .cdp
            .call(
                "Accessibility.getFullAXTree",
                params,
                Some(session),
                Duration::from_secs(30),
            )
            .await
            .map_err(|e| format!("could not read the page ({})", cdp_err(e)))?;
        Ok(snapshot::parse_ax_tree(&r))
    }

    async fn viewport_and_bounds(&self, session: &str) -> (Option<Rect>, HashMap<i64, Rect>) {
        let viewport = self
            .cdp
            .call("Page.getLayoutMetrics", json!({}), Some(session), CMD)
            .await
            .ok()
            .and_then(|m| {
                let v = m.get("cssVisualViewport")?;
                Some(Rect {
                    x: v.get("pageX")?.as_f64()?,
                    y: v.get("pageY")?.as_f64()?,
                    w: v.get("clientWidth")?.as_f64()?,
                    h: v.get("clientHeight")?.as_f64()?,
                })
            });
        let bounds = self
            .cdp
            .call(
                "DOMSnapshot.captureSnapshot",
                json!({"computedStyles": []}),
                Some(session),
                Duration::from_secs(30),
            )
            .await
            .map(|r| snapshot::parse_layout_bounds(&r))
            .unwrap_or_default();
        (viewport, bounds)
    }

    /// The accessibility snapshot of the tab, limited to the viewport unless `full`.
    pub(crate) async fn snapshot(
        &self,
        tab: &str,
        full: bool,
        budget: usize,
    ) -> Result<String, String> {
        let info = self.tab_info(tab)?;
        let main = self.ax_tree(&info.session, None).await?;
        let (viewport, bounds) = if full {
            (None, HashMap::new())
        } else {
            self.viewport_and_bounds(&info.session).await
        };
        let title = main.first().map(|n| n.name.clone()).unwrap_or_default();
        // TODO(M6): only frames whose element is outside the view are left out; the
        // content of a visible frame is listed whole (and cut by the result cap).
        let mut children = self.lock().child_frames(tab);
        let mut hidden_frames = 0;
        if let Some(view) = viewport {
            let outside = self
                .frames_outside_view(&info.session, tab, &children, &bounds, view)
                .await;
            hidden_frames = outside.len();
            children.retain(|(id, _)| !outside.contains(id));
        }
        let frames_note = unread_frames_note(children.len());
        let mut child_trees = Vec::new();
        for (id, frame) in children.iter().take(MAX_FRAMES) {
            if let Some(why) = &frame.blocked {
                child_trees.push((
                    frame.origin.clone(),
                    Err(why.clone()),
                    id.clone(),
                    frame.session.clone(),
                ));
                continue;
            }
            let same_process = frame.session == info.session;
            let tree = self
                .ax_tree(&frame.session, same_process.then_some(id.as_str()))
                .await;
            child_trees.push((
                frame.origin.clone(),
                tree,
                id.clone(),
                frame.session.clone(),
            ));
        }
        let mut lines = Vec::new();
        let mut hidden = 0;
        let mut too_deep = false;
        {
            let mut s = self.lock();
            let t = s.tab_mut(tab).ok_or("That browser tab was closed.")?;
            let refs = &mut t.refs;
            let main_session = info.session.clone();
            let rendered = snapshot::render_tree(
                &main,
                RenderContext {
                    bounds: &bounds,
                    viewport,
                    depth_offset: 0,
                },
                &mut |b| refs.alloc(&main_session, tab, b),
            );
            lines.extend(rendered.lines);
            hidden += rendered.hidden_interactive;
            too_deep |= rendered.too_deep;
            let no_bounds = HashMap::new();
            for (origin, tree, frame_id, session) in &child_trees {
                match tree {
                    Err(why) => lines.push(format!(
                        "- iframe \"{}\" [not shown: {}]",
                        snapshot::clean_text(origin, 100),
                        snapshot::clean_text(why, 100)
                    )),
                    Ok(nodes) => {
                        lines.push(format!(
                            "- iframe \"{}\":",
                            snapshot::clean_text(origin, 100)
                        ));
                        let rendered = snapshot::render_tree(
                            nodes,
                            RenderContext {
                                bounds: &no_bounds,
                                viewport: None,
                                depth_offset: 1,
                            },
                            &mut |b| refs.alloc(session, frame_id, b),
                        );
                        lines.extend(rendered.lines);
                        too_deep |= rendered.too_deep;
                    }
                }
            }
        }
        let header = format!(
            "Page \"{}\" at {}\n",
            snapshot::clean_text(&title, 150),
            snapshot::clean_text(&info.url, 300)
        );
        let mut footer = String::new();
        if hidden > 0 || hidden_frames > 0 {
            let frames = if hidden_frames > 0 {
                format!(" and {hidden_frames} embedded frame(s)")
            } else {
                String::new()
            };
            footer.push_str(&format!(
                "[{hidden} more interactive elements{frames} are outside the view: scroll with browser_press_key PageDown, look for one with browser_find, or call browser_snapshot with full=true]\n"
            ));
        }
        if too_deep {
            footer.push_str(
                "[some very deeply nested content was left out; look for it with browser_find]\n",
            );
        }
        footer.push_str(&frames_note);
        if lines.is_empty() {
            lines.push("(nothing readable in view)".into());
        }
        let room = budget.saturating_sub(header.len() + footer.len() + 120);
        let (body, cut) = snapshot::fit_lines(&lines, room);
        let mut out = header;
        out.push_str(&body);
        if cut {
            out.push_str(
                "[snapshot cut to fit; use browser_find to look for something specific]\n",
            );
        }
        out.push_str(&footer);
        Ok(out)
    }

    /// Frames (and their descendants) whose element in the page lies outside `view`.
    async fn frames_outside_view(
        &self,
        main_session: &str,
        tab: &str,
        children: &[(String, crate::session::Frame)],
        bounds: &HashMap<i64, Rect>,
        view: Rect,
    ) -> std::collections::HashSet<String> {
        let mut outside = std::collections::HashSet::new();
        if bounds.is_empty() {
            return outside;
        }
        for (id, frame) in children {
            if frame.parent.as_deref() != Some(tab) {
                continue;
            }
            let owner = self
                .cdp
                .call(
                    "DOM.getFrameOwner",
                    json!({"frameId": id}),
                    Some(main_session),
                    CMD,
                )
                .await
                .ok()
                .and_then(|r| r.get("backendNodeId").and_then(Value::as_i64));
            let visible = owner
                .and_then(|b| bounds.get(&b))
                .is_some_and(|r| r.intersects(&view));
            if !visible {
                outside.insert(id.clone());
            }
        }
        // Descendants of a frame that is left out are left out too.
        loop {
            let more: Vec<String> = children
                .iter()
                .filter(|(id, f)| {
                    !outside.contains(id) && f.parent.as_ref().is_some_and(|p| outside.contains(p))
                })
                .map(|(id, _)| id.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            outside.extend(more);
        }
        outside
    }

    /// Elements matching `query`, across the page and its frames.
    pub(crate) async fn find(
        &self,
        tab: &str,
        query: &str,
        budget: usize,
    ) -> Result<String, String> {
        let info = self.tab_info(tab)?;
        let main = self.ax_tree(&info.session, None).await?;
        let (viewport, bounds) = self.viewport_and_bounds(&info.session).await;
        let children = self.lock().child_frames(tab);
        let frames_note = unread_frames_note(children.len());
        let mut child_trees = Vec::new();
        for (id, frame) in children.iter().take(MAX_FRAMES) {
            if frame.blocked.is_some() {
                continue;
            }
            let same = frame.session == info.session;
            if let Ok(tree) = self
                .ax_tree(&frame.session, same.then_some(id.as_str()))
                .await
            {
                child_trees.push((tree, id.clone(), frame.session.clone()));
            }
        }
        let limit = (budget / 80).clamp(5, 50);
        let mut lines = Vec::new();
        let mut total = 0;
        {
            let mut s = self.lock();
            let t = s.tab_mut(tab).ok_or("That browser tab was closed.")?;
            let refs = &mut t.refs;
            let session = info.session.clone();
            let (found, n) = snapshot::find_nodes(
                &main,
                query,
                RenderContext {
                    bounds: &bounds,
                    viewport,
                    depth_offset: 0,
                },
                limit,
                &mut |b| refs.alloc(&session, tab, b),
            );
            lines.extend(found);
            total += n;
            let none = HashMap::new();
            for (tree, frame_id, session) in &child_trees {
                let (found, n) = snapshot::find_nodes(
                    tree,
                    query,
                    RenderContext {
                        bounds: &none,
                        viewport: None,
                        depth_offset: 0,
                    },
                    limit.saturating_sub(lines.len()),
                    &mut |b| refs.alloc(session, frame_id, b),
                );
                lines.extend(found.into_iter().map(|l| format!("{l} (in a frame)")));
                total += n;
            }
        }
        if lines.is_empty() {
            let mut out = format!(
                "Nothing on {} matches \"{}\".",
                snapshot::clean_text(&info.url, 200),
                snapshot::clean_text(query, 100)
            );
            if !frames_note.is_empty() {
                out.push_str(&format!("\n{frames_note}"));
            }
            return Ok(out);
        }
        Ok(found_text(
            &lines,
            total,
            &info.url,
            query,
            &frames_note,
            budget,
        ))
    }

    /// Readable text of the page (its main content when it has one) or of one element.
    pub(crate) async fn read_text(
        &self,
        tab: &str,
        target: Option<&RefTarget>,
        offset: usize,
        budget: usize,
    ) -> Result<String, String> {
        let info = self.tab_info(tab)?;
        let text = match target {
            Some(t) => self
                .call_on(
                    t,
                    "function(){ const e = this.nodeType === 1 ? this : this.parentElement; return e ? e.innerText : ''; }",
                    vec![],
                )
                .await?
                .as_str()
                .unwrap_or("")
                .to_string(),
            None => {
                let ctx = isolated_world(&self.cdp, &info.session, tab)
                    .await
                    .map_err(cdp_err)?;
                let expr = "(() => { const b = document.body; if (!b) return ''; const m = document.querySelector('main, article, [role=main]'); const e = (m && m.innerText && m.innerText.trim().length > 400) ? m : b; return e.innerText; })()";
                let r = self
                    .cdp
                    .call(
                        "Runtime.evaluate",
                        json!({"expression": expr, "contextId": ctx, "returnByValue": true}),
                        Some(&info.session),
                        Duration::from_secs(30),
                    )
                    .await
                    .map_err(cdp_err)?;
                r.pointer("/result/value")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            }
        };
        let text = normalise_text(&text);
        let total = text.chars().count();
        let header_room = 300;
        let (page, next) =
            snapshot::page_of_text(&text, offset, budget.saturating_sub(header_room));
        let shown = page.chars().count();
        let mut out = format!(
            "Text of {} (characters {}–{} of {total}):\n{page}\n",
            snapshot::clean_text(&info.url, 200),
            offset.min(total),
            offset.min(total) + shown
        );
        if let Some(next) = next {
            out.push_str(&format!(
                "[more text follows: call browser_read_text with offset={next}]\n"
            ));
        }
        Ok(out)
    }

    // ----- acting ------------------------------------------------------------------------

    /// The offset of a frame's viewport inside the tab's viewport: the content boxes of
    /// the owner iframes, added at every process boundary.
    async fn frame_offset(&self, frame_id: &str) -> Result<(f64, f64), String> {
        let (mut x, mut y) = (0.0, 0.0);
        let mut current = frame_id.to_string();
        for _ in 0..16 {
            let (frame, parent) = {
                let s = self.lock();
                let Some(f) = s.frames.get(&current).cloned() else {
                    break;
                };
                let parent = f.parent.as_ref().and_then(|p| s.frames.get(p).cloned());
                (f, parent)
            };
            let (Some(parent_id), Some(parent)) = (frame.parent.clone(), parent) else {
                break;
            };
            if frame.session != parent.session {
                let owner = self
                    .cdp
                    .call(
                        "DOM.getFrameOwner",
                        json!({"frameId": current}),
                        Some(&parent.session),
                        CMD,
                    )
                    .await
                    .map_err(cdp_err)?;
                let backend = owner
                    .get("backendNodeId")
                    .and_then(Value::as_i64)
                    .ok_or("could not find the frame on the page")?;
                let model = self
                    .cdp
                    .call(
                        "DOM.getBoxModel",
                        json!({"backendNodeId": backend}),
                        Some(&parent.session),
                        CMD,
                    )
                    .await
                    .map_err(cdp_err)?;
                let content: Vec<f64> = model
                    .pointer("/model/content")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_f64).collect())
                    .unwrap_or_default();
                if content.len() >= 2 {
                    x += content[0];
                    y += content[1];
                }
            }
            current = parent_id;
        }
        Ok((x, y))
    }

    /// Scrolls the element into view and returns its centre in the tab's viewport.
    pub(crate) async fn point_of(&self, target: &RefTarget) -> Result<(f64, f64), String> {
        let gone = |_| "That element is no longer on the page. Take a new snapshot.".to_string();
        let _ = self
            .cdp
            .call(
                "DOM.scrollIntoViewIfNeeded",
                json!({"backendNodeId": target.backend}),
                Some(&target.session),
                CMD,
            )
            .await;
        self.wait_for_paint(&target.session, &target.frame_id).await;
        let quads = self
            .cdp
            .call(
                "DOM.getContentQuads",
                json!({"backendNodeId": target.backend}),
                Some(&target.session),
                CMD,
            )
            .await
            .map_err(gone)?;
        let quads: Vec<Vec<f64>> = quads
            .get("quads")
            .and_then(Value::as_array)
            .map(|qs| {
                qs.iter()
                    .filter_map(|q| {
                        q.as_array()
                            .map(|a| a.iter().filter_map(Value::as_f64).collect())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (cx, cy) = quad_center(&quads)
            .ok_or("That element is not visible on the page (it has no size).")?;
        let (ox, oy) = self.frame_offset(&target.frame_id).await?;
        Ok((cx + ox, cy + oy))
    }

    /// Waits until the frame has painted twice (two animation frames, at most 1 s), so
    /// the browser routes input to what the frame shows now: a frame in another process
    /// that has not painted yet would let a click fall through to the page behind it.
    async fn wait_for_paint(&self, session: &str, frame_id: &str) {
        let Ok(ctx) = isolated_world(&self.cdp, session, frame_id).await else {
            return;
        };
        let _ = self
            .cdp
            .call(
                "Runtime.evaluate",
                json!({
                    "expression": "new Promise(r => { const t = setTimeout(r, 1000); requestAnimationFrame(() => requestAnimationFrame(() => { clearTimeout(t); r(); })); })",
                    "contextId": ctx,
                    "awaitPromise": true,
                }),
                Some(session),
                Duration::from_secs(2),
            )
            .await;
    }

    /// Refuses a click whose point is covered by another element (an overlay could
    /// otherwise take a click meant for something harmless). Returns the element the click
    /// lands on: `target`, or something inside it, which may be a control of its own.
    pub(crate) async fn check_not_covered(
        &self,
        tab: &str,
        target: &RefTarget,
        x: f64,
        y: f64,
    ) -> Result<RefTarget, String> {
        let hit = self.element_at(tab, x, y).await?;
        if hit.session == target.session && hit.backend == target.backend {
            return Ok(hit);
        }
        if hit.session != target.session {
            // The hit test stopped at an element of another process. That is fine only if
            // it is the element holding the target's own frame (the frame was not
            // attached when the hit test ran); anything else covers the target.
            let mut current = target.frame_id.clone();
            loop {
                let parent = self
                    .lock()
                    .frames
                    .get(&current)
                    .and_then(|f| f.parent.clone());
                let Some(parent) = parent else { break };
                let parent_session = self.lock().frames.get(&parent).map(|f| f.session.clone());
                if parent_session.as_deref() == Some(hit.session.as_str()) {
                    let owner = self
                        .cdp
                        .call(
                            "DOM.getFrameOwner",
                            json!({"frameId": current}),
                            Some(&hit.session),
                            CMD,
                        )
                        .await
                        .map_err(cdp_err)?;
                    if owner.get("backendNodeId").and_then(Value::as_i64) == Some(hit.backend) {
                        return Ok(hit);
                    }
                    break;
                }
                current = parent;
            }
            return Err("Another element covers that spot of the page. Scroll, or close what covers it, and take a new snapshot.".into());
        }
        if hit.frame_id != target.frame_id {
            return Err(
                "Another frame covers that element. Close what covers it and take a new snapshot."
                    .into(),
            );
        }
        let ctx = isolated_world(&self.cdp, &target.session, &target.frame_id)
            .await
            .map_err(cdp_err)?;
        let t = resolve_node(&self.cdp, &target.session, target.backend, ctx)
            .await
            .map_err(cdp_err)?;
        let h = resolve_node(&self.cdp, &target.session, hit.backend, ctx)
            .await
            .map_err(cdp_err)?;
        let r = self
            .cdp
            .call(
                "Runtime.callFunctionOn",
                json!({
                    "objectId": t,
                    "functionDeclaration": HIT_IS_ELEMENT_JS,
                    "arguments": [{"objectId": h}],
                    "returnByValue": true
                }),
                Some(&target.session),
                CMD,
            )
            .await
            .map_err(cdp_err)?;
        if r.pointer("/result/value").and_then(Value::as_bool) == Some(true) {
            Ok(hit)
        } else {
            Err("Another element covers that element on the page. Scroll, or close what covers it, and take a new snapshot.".into())
        }
    }

    /// A left click at a point of the tab's viewport (CSS pixels).
    pub(crate) async fn click_at(&self, tab: &str, x: f64, y: f64) -> Result<(), String> {
        let info = self.tab_info(tab)?;
        for (kind, buttons, count) in [
            ("mouseMoved", 0, 0),
            ("mousePressed", 1, 1),
            ("mouseReleased", 0, 1),
        ] {
            let mut params = json!({"type": kind, "x": x, "y": y, "buttons": buttons});
            if kind != "mouseMoved" {
                params["button"] = json!("left");
                params["clickCount"] = json!(count);
            }
            self.cdp
                .call("Input.dispatchMouseEvent", params, Some(&info.session), CMD)
                .await
                .map_err(cdp_err)?;
        }
        Ok(())
    }

    /// Clicks `target` at `(x, y)`. In a cross-site frame (another process) the browser
    /// routes input by what that process last painted; a frame that has not painted yet
    /// lets the click fall through to the page behind it. There the click is confirmed by
    /// a listener on the frame's window (in the isolated world) and tried once more if it did
    /// not arrive. Where in the frame it lands was checked before; the element itself may see
    /// no `mousedown` (a styled checkbox is pressed through its label). A click that falls
    /// through reaches only the frame's own element in the page, which does nothing.
    pub(crate) async fn click_element(
        &self,
        tab: &str,
        target: &RefTarget,
        x: f64,
        y: f64,
    ) -> Result<(), String> {
        let info = self.tab_info(tab)?;
        if target.session == info.session {
            return self.click_at(tab, x, y).await;
        }
        for attempt in 0..2 {
            let armed = self.arm_mousedown(target).await;
            self.click_at(tab, x, y).await?;
            let Some(promise) = armed else {
                return Ok(());
            };
            let landed = self
                .cdp
                .call(
                    "Runtime.awaitPromise",
                    json!({"promiseObjectId": promise, "returnByValue": true}),
                    Some(&target.session),
                    Duration::from_secs(3),
                )
                .await
                .ok()
                .and_then(|r| r.pointer("/result/value").and_then(Value::as_bool))
                .unwrap_or(true);
            if landed {
                return Ok(());
            }
            if attempt == 0 {
                self.wait_for_paint(&target.session, &target.frame_id).await;
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
        Err("The click did not reach the element inside the embedded frame (it was not ready). Take a new snapshot and try again.".into())
    }

    /// Installs a one-shot listener for a press anywhere in the element's frame and returns
    /// the id of a promise that resolves to whether it fired (false after 1.5 s). A page that
    /// keeps `mousedown` to itself may still let `pointerdown` through.
    async fn arm_mousedown(&self, target: &RefTarget) -> Option<String> {
        let ctx = isolated_world(&self.cdp, &target.session, &target.frame_id)
            .await
            .ok()?;
        let object = resolve_node(&self.cdp, &target.session, target.backend, ctx)
            .await
            .ok()?;
        let r = self
            .cdp
            .call(
                "Runtime.callFunctionOn",
                json!({
                    "objectId": object,
                    "functionDeclaration": "function(){ const w = (this.element || this).ownerDocument.defaultView; return new Promise(r => { const kinds = ['pointerdown', 'mousedown']; const end = (hit) => { clearTimeout(t); for (const k of kinds) w.removeEventListener(k, on, true); r(hit); }; const on = (e) => { if (e.isTrusted) end(true); }; const t = setTimeout(() => end(false), 1500); for (const k of kinds) w.addEventListener(k, on, true); }); }",
                    "returnByValue": false,
                    "awaitPromise": false,
                }),
                Some(&target.session),
                CMD,
            )
            .await
            .ok()?;
        r.pointer("/result/objectId")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    /// Focuses the element, optionally selects what it holds, and inserts `text`. Without
    /// `clear`, the text goes where the caret stands in a field that already has the focus,
    /// and after what any other field holds. Date and time fields are set to `text`.
    pub(crate) async fn type_into(
        &self,
        tab: &str,
        target: &RefTarget,
        text: &str,
        clear: bool,
    ) -> Result<(), String> {
        let info = self.tab_info(tab)?;
        let _ = self
            .cdp
            .call(
                "DOM.scrollIntoViewIfNeeded",
                json!({"backendNodeId": target.backend}),
                Some(&target.session),
                CMD,
            )
            .await;
        let to_end = !clear
            && !text.is_empty()
            && self
                .call_on(
                    target,
                    concat!("function(){ ", focused_js!(), " return has; }"),
                    vec![],
                )
                .await?
                .as_bool()
                != Some(true);
        self.cdp
            .call(
                "DOM.focus",
                json!({"backendNodeId": target.backend}),
                Some(&target.session),
                CMD,
            )
            .await
            .map_err(|e| format!("could not focus that field ({})", cdp_err(e)))?;
        let focused = self
            .call_on(
                target,
                concat!(
                    "function(clear, toEnd){ ",
                    focused_js!(),
                    r#" if (!has) return false; if (clear || toEnd) { if (typeof me.select === 'function' && 'value' in me) { if (clear) me.select(); else { try { me.setSelectionRange(me.value.length, me.value.length); } catch (e) { getSelection().modify('move', 'forward', 'documentboundary'); } } } else if (me.isContentEditable) { const r = document.createRange(); r.selectNodeContents(me); if (toEnd) r.collapse(false); const s = getSelection(); s.removeAllRanges(); s.addRange(r); } } return true; }"#
                ),
                vec![json!({"value": clear}), json!({"value": to_end})],
            )
            .await?;
        if focused.as_bool() != Some(true) {
            return Err(
                "That field did not take the focus (the page moved it). Take a new snapshot."
                    .into(),
            );
        }
        let set = self
            .call_on(
                target,
                SET_DATE_JS,
                vec![json!({"value": text}), json!({"value": clear})],
            )
            .await?;
        match set.as_str() {
            None => {}
            Some("ok") => return Ok(()),
            Some("locked") => {
                return Err("That field cannot be changed (it is read-only or disabled).".into());
            }
            Some(kind) => {
                return Err(format!(
                    "\"{}\" is not a value this {kind} field takes. Write it as {}.",
                    snapshot::clean_text(text, 60),
                    date_format(kind)
                ));
            }
        }
        if text.is_empty() {
            if clear {
                self.press(tab, &crate::keys::parse_key("Delete")?).await?;
            }
            return Ok(());
        }
        self.cdp
            .call(
                "Input.insertText",
                json!({"text": text}),
                Some(&info.session),
                CMD,
            )
            .await
            .map_err(cdp_err)?;
        Ok(())
    }

    /// Chooses an option of a `<select>` by value or label.
    pub(crate) async fn select_option(
        &self,
        target: &RefTarget,
        value: &str,
    ) -> Result<(), String> {
        let ok = self
            .call_on(
                target,
                "function(v){ const s = this; if (!s.options) return 'not-select'; const o = [...s.options].find(o => o.value === v || o.label === v || o.text.trim() === v); if (!o) return 'no-option'; s.selectedIndex = o.index; s.dispatchEvent(new Event('input', {bubbles: true})); s.dispatchEvent(new Event('change', {bubbles: true})); return 'ok'; }",
                vec![json!({"value": value})],
            )
            .await?;
        match ok.as_str() {
            Some("ok") => Ok(()),
            Some("no-option") => Err(format!(
                "that list has no option \"{}\"",
                snapshot::clean_text(value, 80)
            )),
            _ => Err("that element is not a drop-down list".into()),
        }
    }

    /// Presses and releases one key (with modifiers) in the tab.
    pub(crate) async fn press(&self, tab: &str, key: &KeyPress) -> Result<(), String> {
        let info = self.tab_info(tab)?;
        for params in key.events() {
            self.cdp
                .call("Input.dispatchKeyEvent", params, Some(&info.session), CMD)
                .await
                .map_err(cdp_err)?;
        }
        Ok(())
    }

    /// A PNG of the viewport (base64) and the device pixel ratio.
    pub(crate) async fn screenshot(&self, tab: &str) -> Result<(String, f64), String> {
        let info = self.tab_info(tab)?;
        let r = self
            .cdp
            .call(
                "Page.captureScreenshot",
                json!({"format": "png", "captureBeyondViewport": false}),
                Some(&info.session),
                Duration::from_secs(30),
            )
            .await
            .map_err(cdp_err)?;
        let data = r
            .get("data")
            .and_then(Value::as_str)
            .ok_or("the browser returned no image")?
            .to_string();
        let dpr = self.device_pixel_ratio(tab).await;
        if let Some(t) = self.lock().tab_mut(tab) {
            t.screenshot_dpr = Some(dpr);
        }
        Ok((data, dpr))
    }

    /// Waits briefly for the background `about:blank` navigation triggered by a refused
    /// real address (0.6.0 E4.3) to finish its CDP call so it cannot race with a subsequent
    /// navigation on the same tab.
    async fn wait_refused_blank(&self, tab: &str, target_seq: u64, cancel: &CancellationToken) {
        if target_seq == 0 {
            return;
        }
        let tab_id = tab.to_string();
        let _ = self
            .wait_for(
                move |s| s.tab(&tab_id).is_none_or(|t| t.blanked_seq >= target_seq),
                Instant::now() + Duration::from_secs(2),
                cancel,
            )
            .await;
    }

    /// Navigates the tab and waits for the page to load.
    pub(crate) async fn navigate(
        &self,
        tab: &str,
        url: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<String>, String> {
        let session = self.tab_session(tab)?;
        let started = Instant::now();
        let (stop_before, refused_before, was_refused) = {
            let mut s = self.lock();
            if let Some(t) = s.tab_mut(tab) {
                t.explicit_nav_seq += 1;
                (t.stop_seq, t.refused_seq, t.refused_address.is_some())
            } else {
                (0, 0, false)
            }
        };
        let budget = self.config.navigation_timeout + self.config.approval_timeout;
        let r = self
            .cdp
            .call_cancellable(
                "Page.navigate",
                json!({"url": url}),
                Some(&session),
                budget,
                cancel,
            )
            .await
            .map_err(cdp_err)?;
        let fresh_refusal = self
            .lock()
            .tab(tab)
            .filter(|t| t.refused_seq > refused_before)
            .map(|t| t.refused_seq);
        if let Some(seq) = fresh_refusal {
            self.wait_refused_blank(tab, seq, cancel).await;
            return Err(crate::server::REFUSED_ADDRESS.into());
        }
        if let Some(error) = r
            .get("errorText")
            .and_then(Value::as_str)
            .filter(|e| !e.is_empty())
        {
            return Err(self.explain_failure(error, started));
        }
        let Some(loader) = r
            .get("loaderId")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            if self.tab_refused_address(tab).is_some() {
                let seq = self.lock().tab(tab).map(|t| t.refused_seq).unwrap_or(0);
                self.wait_refused_blank(tab, seq, cancel).await;
                return Err(crate::server::REFUSED_ADDRESS.into());
            }
            return Ok(None);
        };
        let tab_id = tab.to_string();
        let done = self
            .wait_with_holds(
                tab,
                move |s| {
                    s.tab(&tab_id).is_some_and(|t| {
                        t.refused_seq > refused_before
                            || t.loaded_loader.as_deref() == Some(loader.as_str())
                            || (t.stop_seq > stop_before
                                && (!was_refused || t.refused_address.is_none()))
                    })
                },
                cancel,
            )
            .await;
        if self.tab_refused_address(tab).is_some() {
            let seq = self.lock().tab(tab).map(|t| t.refused_seq).unwrap_or(0);
            self.wait_refused_blank(tab, seq, cancel).await;
            return Err(crate::server::REFUSED_ADDRESS.into());
        }
        match done {
            Wait::Done => Ok(None),
            Wait::Timeout => Ok(Some(format!(
                "The page is still loading after {} s; what is shown may be incomplete.",
                self.config.navigation_timeout.as_secs()
            ))),
            Wait::Cancelled => Err("Stopped by the user.".into()),
            Wait::Closed => Err("The browser closed.".into()),
        }
    }

    /// Why a navigation failed, in words.
    pub(crate) fn explain_failure(&self, error: &str, since: Instant) -> String {
        let block = self.lock().block_since(since);
        match (error, block) {
            (_, Some(why)) => format!("The navigation was blocked: {why}."),
            ("net::ERR_NAME_NOT_RESOLVED", None) => {
                "That address does not exist (the name could not be resolved).".into()
            }
            (other, None) => format!("The page could not be loaded ({other})."),
        }
    }

    /// Waits for `cond` with the navigation timeout, extended while a request of the tab
    /// is held for approval.
    pub(crate) async fn wait_with_holds(
        &self,
        tab: &str,
        cond: impl Fn(&crate::session::State) -> bool,
        cancel: &CancellationToken,
    ) -> Wait {
        let mut deadline = Instant::now() + self.config.navigation_timeout;
        let hard_stop = deadline + self.config.approval_timeout;
        loop {
            match self.wait_for(&cond, deadline, cancel).await {
                Wait::Timeout
                    if self.lock().held_for_tab(tab) > 0 && Instant::now() < hard_stop =>
                {
                    deadline = Instant::now() + Duration::from_secs(1);
                }
                other => return other,
            }
        }
    }

    /// After a click or key press: if the main frame started navigating within a short
    /// window, waits for it to settle. Returns whether it navigated.
    pub(crate) async fn settle_after_action(
        &self,
        tab: &str,
        nav_before: u64,
        stop_before: u64,
        cancel: &CancellationToken,
    ) -> Result<bool, String> {
        let tab_id = tab.to_string();
        let started = self
            .wait_for(
                |s| {
                    s.tab(&tab_id).is_some_and(|t| t.nav_seq > nav_before)
                        || s.held_for_tab(&tab_id) > 0
                },
                Instant::now() + Duration::from_millis(700),
                cancel,
            )
            .await;
        match started {
            Wait::Cancelled => return Err("Stopped by the user.".into()),
            Wait::Closed => return Err("The browser closed.".into()),
            Wait::Timeout => return Ok(false),
            Wait::Done => {}
        }
        // Settled: nothing held, the main frame not loading, and either it stopped
        // loading since the action or nothing happened for a moment (a download, a
        // cancelled or blocked navigation never stops loading because it never started).
        let quiet = Duration::from_millis(800);
        let mut deadline = Instant::now() + self.config.navigation_timeout;
        let hard_stop = deadline + self.config.approval_timeout;
        loop {
            let (settled, held) = {
                let s = self.lock();
                match s.tab(tab) {
                    None => (true, 0),
                    Some(t) => {
                        let held = s.held_for_tab(tab);
                        let calm = t.last_nav_event.is_none_or(|at| at.elapsed() >= quiet);
                        (
                            held == 0 && !t.loading && (t.stop_seq > stop_before || calm),
                            held,
                        )
                    }
                }
            };
            if settled {
                return Ok(true);
            }
            if self.cdp.is_closed() {
                return Err("The browser closed.".into());
            }
            let now = Instant::now();
            if now >= deadline {
                if held > 0 && now < hard_stop {
                    deadline = now + Duration::from_secs(1);
                } else {
                    return Ok(true);
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                _ = cancel.cancelled() => return Err("Stopped by the user.".into()),
            }
        }
    }

    /// The previous history entry of the tab: (entry id, URL).
    pub(crate) async fn previous_entry(&self, tab: &str) -> Result<Option<(i64, String)>, String> {
        let info = self.tab_info(tab)?;
        let h = self
            .cdp
            .call(
                "Page.getNavigationHistory",
                json!({}),
                Some(&info.session),
                CMD,
            )
            .await
            .map_err(cdp_err)?;
        let index = h.get("currentIndex").and_then(Value::as_i64).unwrap_or(0);
        if index <= 0 {
            return Ok(None);
        }
        let entry = h
            .get("entries")
            .and_then(Value::as_array)
            .and_then(|e| e.get((index - 1) as usize));
        Ok(entry.and_then(|e| Some((e.get("id")?.as_i64()?, e.get("url")?.as_str()?.to_string()))))
    }

    /// Goes to a history entry and waits for it to settle.
    pub(crate) async fn go_to_entry(
        &self,
        tab: &str,
        entry: i64,
        cancel: &CancellationToken,
    ) -> Result<(), String> {
        let info = self.tab_info(tab)?;
        let (nav_before, stop_before) = {
            let s = self.lock();
            s.tab(tab)
                .map(|t| (t.nav_seq, t.stop_seq))
                .unwrap_or((0, 0))
        };
        self.cdp
            .call_cancellable(
                "Page.navigateToHistoryEntry",
                json!({"entryId": entry}),
                Some(&info.session),
                CMD,
                cancel,
            )
            .await
            .map_err(cdp_err)?;
        self.settle_after_action(tab, nav_before, stop_before, cancel)
            .await
            .map(|_| ())
    }
}

/// Collapses runs of blank lines and trailing spaces in page text.
pub fn normalise_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_shadow_roots_are_found_at_any_depth_and_others_are_not() {
        let node = json!({
            "nodeName": "X-A", "backendNodeId": 1,
            "shadowRoots": [{
                "shadowRootType": "closed", "backendNodeId": 2,
                "children": [
                    {"backendNodeId": 3, "shadowRoots": [{"shadowRootType": "closed", "backendNodeId": 4}]},
                    {"backendNodeId": 5, "shadowRoots": [{"shadowRootType": "user-agent", "backendNodeId": 6}]},
                    {"backendNodeId": 7, "shadowRoots": [{"shadowRootType": "open", "backendNodeId": 8,
                        "children": [{"backendNodeId": 9, "shadowRoots": [{"shadowRootType": "closed", "backendNodeId": 10}]}]}]},
                ],
            }],
        });
        assert_eq!(own_closed_root(&node), Some(2));
        let mut found = closed_roots_in(&node);
        found.sort_unstable();
        assert_eq!(found, [2, 4, 10]);
        assert!(closed_roots_in(&Value::Null).is_empty());
    }

    #[test]
    fn device_pixels_are_divided_by_the_ratio() {
        assert_eq!(device_to_css(200.0, 100.0, 2.0), (100.0, 50.0));
        assert_eq!(device_to_css(150.0, 75.0, 1.5), (100.0, 50.0));
        assert_eq!(
            device_to_css(10.0, 10.0, 0.0),
            (10.0, 10.0),
            "bad ratio means 1"
        );
        assert_eq!(device_to_css(10.0, 10.0, f64::NAN), (10.0, 10.0));
    }

    #[test]
    fn quad_centres_skip_empty_quads() {
        let empty = vec![5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0];
        let real = vec![10.0, 10.0, 30.0, 10.0, 30.0, 20.0, 10.0, 20.0];
        assert_eq!(quad_center(&[empty.clone(), real]), Some((20.0, 15.0)));
        assert_eq!(quad_center(&[empty]), None);
        assert_eq!(quad_center(&[vec![1.0, 2.0]]), None);
        assert_eq!(quad_center(&[]), None);
    }

    #[test]
    fn quad_bounds_and_containment() {
        let r = quad_bounds(&[100.0, 50.0, 300.0, 50.0, 300.0, 150.0, 100.0, 150.0]).unwrap();
        assert_eq!(
            r,
            Rect {
                x: 100.0,
                y: 50.0,
                w: 200.0,
                h: 100.0
            }
        );
        assert!(r.contains(100.0, 50.0));
        assert!(r.contains(299.0, 149.0));
        assert!(!r.contains(300.0, 100.0), "the right edge is outside");
        assert!(!r.contains(99.0, 100.0));
        assert!(!r.contains(150.0, 151.0));
        assert_eq!(quad_bounds(&[1.0, 2.0]), None);
    }

    #[test]
    fn png_header_size() {
        use base64::Engine;
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&1280u32.to_be_bytes());
        png.extend_from_slice(&800u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        assert_eq!(png_size(&b64), Some((1280, 800)));
        assert_eq!(png_size("bm90IGEgcG5n"), None);
    }

    #[test]
    fn a_search_says_how_many_matches_it_left_out() {
        let lines: Vec<String> = (0..21)
            .map(|i| format!("- link \"{}\" [ref=e{i}]", "x".repeat(200)))
            .collect();
        let out = found_text(&lines, 25, "https://a.example/", "x", "", 1750);
        let listed = out.matches("[ref=e").count();
        assert!(listed > 0 && listed < 21, "{out}");
        assert!(
            out.contains(&format!("[{} more not listed;", 25 - listed)),
            "{out}"
        );
        let out = found_text(&lines[..2], 2, "https://a.example/", "x", "", 4000);
        assert!(!out.contains("not listed"), "{out}");
    }

    #[test]
    fn frames_that_are_not_read_are_mentioned() {
        assert_eq!(unread_frames_note(0), "");
        assert_eq!(unread_frames_note(MAX_FRAMES), "");
        let note = unread_frames_note(MAX_FRAMES + 2);
        assert!(note.starts_with("[2 more embedded frame(s)"), "{note}");
        let out = found_text(
            &["- link".into()],
            1,
            "https://a.example/",
            "x",
            &note,
            4000,
        );
        assert!(out.ends_with(&note), "{out}");
    }

    #[test]
    fn text_is_normalised() {
        assert_eq!(normalise_text("a  \n\n\n\nb\n  \nc  "), "a\n\nb\n\nc");
    }
}
