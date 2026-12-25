import { icon } from "./icons.js";
import { applyTheme, on, post } from "./ipc.js";

const root = document.getElementById("notes");
let state = null;
let notes = [];
let activeId = null;
let statusText = "Encrypted at rest";
let saveTimer = null;

function esc(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function parseChecklist(content) {
  const lines = String(content || "").split(/\r?\n/);
  const items = [];
  lines.forEach((line, idx) => {
    if (line.startsWith("- [ ] ")) items.push({ idx, done: false, text: line.slice(6) });
    else if (line.startsWith("- [x] ") || line.startsWith("- [X] ")) items.push({ idx, done: true, text: line.slice(6) });
  });
  return items;
}

function activeNote() {
  return notes.find((n) => n.id === activeId) || notes[0] || null;
}

function scheduleSave(note) {
  statusText = "Saving...";
  const st = document.getElementById("notes-status");
  if (st) st.textContent = statusText;
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    post("save_note", {
      id: note.id,
      space_id: state?.active_space_id || "space-personal",
      tab_id: note.tab_id || undefined,
      title: note.title || "Untitled",
      content: note.content || "",
    });
    statusText = "Saved (encrypted)";
    const el = document.getElementById("notes-status");
    if (el) el.textContent = statusText;
  }, 240);
}

function render() {
  if (state) applyTheme(state.settings, state.active_custom_theme);
  const note = activeNote();
  const checks = note ? parseChecklist(note.content) : [];

  root.innerHTML = `
    <div class="notes-hdr">
      <div class="notes-hdr-title">${icon("notes")}<span>Notes</span></div>
      <div style="display:flex;gap:4px;">
        <button class="icon-btn" id="note-new" type="button" title="New note" aria-label="New note">${icon("plus")}</button>
        <button class="icon-btn" id="note-close" type="button" title="Close notes" aria-label="Close notes">${icon("close")}</button>
      </div>
    </div>
    ${notes.length > 1 ? `
    <div class="notes-list-bar">
      ${notes.map((n) => `
        <button class="note-chip ${note && n.id === note.id ? "active" : ""}" type="button" data-nid="${esc(n.id)}">${esc(n.title || "Untitled")}</button>`).join("")}
    </div>` : ""}
    ${note ? `
      <div class="notes-body">
        <input id="note-title" class="note-title-input" type="text" value="${esc(note.title)}" placeholder="Note title" aria-label="Note title" />
        ${checks.length ? `
          <div class="checklist">
            ${checks.map((c) => `
              <button class="chk-item ${c.done ? "done" : ""}" type="button" data-chk-idx="${c.idx}" aria-pressed="${c.done}">
                <span>${c.done ? icon("check") : icon("spacePersonal")}</span>
                <span style="text-align:left;flex:1;">${esc(c.text)}</span>
              </button>`).join("")}
          </div>` : ""}
        <div class="notes-src-label">Markdown source</div>
        <textarea id="note-content" class="note-textarea" placeholder="Write notes or add checklist lines with - [ ] Task" aria-label="Note content">${esc(note.content)}</textarea>
        <div class="notes-toolbar">
          <div class="row-gap">
            <button class="btn-secondary" id="note-add-chk" type="button" style="padding:5px 9px;font-size:11px;">+ Task</button>
            <button class="btn-secondary" id="note-attach" type="button" style="padding:5px 9px;font-size:11px;">Attach</button>
            <button class="btn-secondary" id="note-clip-page" type="button" style="padding:5px 9px;font-size:11px;">Clip</button>
            <button class="btn-secondary" id="note-distill-page" type="button" style="padding:5px 9px;font-size:11px;">Distill</button>
            <button class="btn-secondary" id="note-snap-page" type="button" style="padding:5px 9px;font-size:11px;" title="Capture page PNG into note">Snap</button>
          </div>
          <button class="btn-secondary btn-danger" id="note-del" type="button" title="Delete note" aria-label="Delete note">${icon("trash")}</button>
        </div>
      </div>` : `
      <div class="notes-body" style="justify-content:center;align-items:center;text-align:center;color:var(--text-muted);">
        <p style="font-size:12px;">No notes in this Space yet.</p>
        <button class="btn-primary" id="note-empty-new" type="button">Create First Note</button>
      </div>`}
    <div class="notes-footer">
      <span id="notes-status">${esc(statusText)}</span>
      <span>AES-256-GCM</span>
    </div>
  `;

  document.getElementById("note-close").onclick = () => post("toggle_notes");
  const newBtn = document.getElementById("note-new");
  const createNote = () => {
    const id = `note-${Date.now()}`;
    const entry = {
      id,
      space_id: state?.active_space_id || "space-personal",
      tab_id: state?.active_tab_id || null,
      title: "Quick Note",
      content: "- [ ] First task\n",
      updated_ms: Date.now(),
    };
    notes.unshift(entry);
    activeId = id;
    post("save_note", entry);
    render();
  };
  newBtn.onclick = createNote;
  const emptyNew = document.getElementById("note-empty-new");
  if (emptyNew) emptyNew.onclick = createNote;

  root.querySelectorAll("[data-nid]").forEach((b) => {
    b.onclick = () => { activeId = b.dataset.nid; render(); };
  });

  if (note) {
    document.getElementById("note-title").oninput = (e) => {
      note.title = e.target.value;
      scheduleSave(note);
    };
    document.getElementById("note-content").oninput = (e) => {
      note.content = e.target.value;
      scheduleSave(note);
    };
    document.getElementById("note-add-chk").onclick = () => {
      note.content = (note.content ? note.content.replace(/\s*$/, "") + "\n" : "") + "- [ ] New item\n";
      scheduleSave(note);
      render();
    };
    document.getElementById("note-attach").onclick = () => {
      const tab = state?.tabs?.find((t) => t.id === state.active_tab_id);
      if (tab && tab.url && tab.url !== "about:blank") {
        note.content = (note.content ? note.content + "\n" : "") + `${tab.title}: ${tab.url}\n`;
        scheduleSave(note);
        render();
      }
    };
    const clipBtn = document.getElementById("note-clip-page");
    if (clipBtn) clipBtn.onclick = () => post("clip_page_to_note");
    const distillBtn = document.getElementById("note-distill-page");
    if (distillBtn) {
      distillBtn.onclick = () => {
        statusText = "Distilling page...";
        const st = document.getElementById("notes-status");
        if (st) st.textContent = statusText;
        post("distill_page_to_note", { mode: "summary" });
      };
    }
    const snapBtn = document.getElementById("note-snap-page");
    if (snapBtn) {
      snapBtn.onclick = () => {
        statusText = "Capturing page...";
        const st = document.getElementById("notes-status");
        if (st) st.textContent = statusText;
        post("capture_page", { attach_to_note: true });
      };
    }
    document.getElementById("note-del").onclick = () => {
      const delId = note.id;
      notes = notes.filter((n) => n.id !== delId);
      activeId = notes[0]?.id || null;
      post("delete_note", { id: delId });
      render();
    };
    root.querySelectorAll("[data-chk-idx]").forEach((btn) => {
      btn.onclick = () => {
        const idx = Number(btn.dataset.chkIdx);
        const lines = String(note.content || "").split(/\r?\n/);
        if (lines[idx]?.startsWith("- [ ] ")) lines[idx] = "- [x] " + lines[idx].slice(6);
        else if (lines[idx]?.startsWith("- [x] ") || lines[idx]?.startsWith("- [X] ")) lines[idx] = "- [ ] " + lines[idx].slice(6);
        note.content = lines.join("\n");
        scheduleSave(note);
        render();
      };
    });
  }
}

on("state", (s) => { state = s; if (s) applyTheme(s.settings, s.active_custom_theme); });
on("notes_data", (d) => {
  notes = d.items || [];
  if (!activeId || !notes.some((n) => n.id === activeId)) activeId = notes[0]?.id || null;
  render();
});

post("get_notes");
post("init");
