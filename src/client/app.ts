// The only script on most pages. Everything works without it; this adds:
// - a double-submit guard on every form (no duplicate comments or meetups)
// - the gallery photo uploader (preview, drag & drop, upload with fetch)
// - tap-to-create on the week grid
// - scrolling today's column into view on narrow screens
// Built by scripts/build-assets.mjs into server/assets/app.js.

function onReady(fn: () => void) {
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", fn);
  else fn();
}

// ── Double-submit guard ─────────────────────────────────────────────────────

function guardForms() {
  document.addEventListener("submit", (e) => {
    const form = e.target as HTMLFormElement;
    if (form.hasAttribute("data-uploader")) return; // handled below
    const confirmText = form.getAttribute("data-confirm");
    if (confirmText && !window.confirm(confirmText)) {
      e.preventDefault();
      return;
    }
    if (form.dataset.submitting === "1") {
      e.preventDefault();
      return;
    }
    form.dataset.submitting = "1";
    // Disable after the browser has read the clicked button's name/value
    setTimeout(() => {
      form.querySelectorAll<HTMLButtonElement>("button[type=submit], button:not([type])").forEach((b) => {
        b.disabled = true;
        b.setAttribute("aria-busy", "true");
        const busy = b.getAttribute("data-busy-label");
        if (busy) b.textContent = busy;
      });
    }, 0);
  });
  // Coming back with the back button restores the page from cache: unlock it
  window.addEventListener("pageshow", (e) => {
    if (!e.persisted) return;
    document.querySelectorAll<HTMLFormElement>("form[data-submitting]").forEach((f) => {
      delete f.dataset.submitting;
      f.querySelectorAll<HTMLButtonElement>("button[aria-busy]").forEach((b) => {
        b.disabled = false;
        b.removeAttribute("aria-busy");
      });
    });
  });
}

// ── Photo uploader ──────────────────────────────────────────────────────────

const MAX_BYTES = 5 * 1024 * 1024;

function setupUploader(form: HTMLFormElement) {
  const meetupId = form.getAttribute("data-uploader") ?? "";
  const drop = form.querySelector<HTMLElement>("[data-drop]")!;
  const preview = form.querySelector<HTMLElement>("[data-preview]")!;
  const previewImg = preview.querySelector("img")!;
  const placeholder = form.querySelector<HTMLElement>("[data-placeholder]")!;
  const input = form.querySelector<HTMLInputElement>("input[type=file]")!;
  const caption = form.querySelector<HTMLInputElement>("input[name=caption]")!;
  const errorEl = form.querySelector<HTMLElement>("[data-error]")!;
  const afterPick = form.querySelectorAll<HTMLElement>("[data-after-pick]");
  const submitBtn = form.querySelector<HTMLButtonElement>("button[type=submit]")!;
  const cancelBtn = form.querySelector<HTMLButtonElement>("[data-cancel]")!;
  const submitLabel = submitBtn.textContent ?? "add to gallery";
  let file: File | null = null;
  let url: string | null = null;
  let pending = false;

  const showError = (msg: string | null) => {
    errorEl.textContent = msg ?? "";
    errorEl.hidden = !msg;
  };
  const setDragging = (on: boolean) => {
    drop.style.border = on ? "2.5px dashed var(--color-clay-rust)" : "2.5px dashed rgba(44,24,16,0.35)";
    drop.style.background = on ? "rgba(184,92,42,0.06)" : "rgba(245,240,232,0.7)";
  };
  const render = () => {
    const has = !!file;
    preview.hidden = !has;
    placeholder.hidden = has;
    drop.style.padding = has ? "12px" : "32px 16px";
    drop.style.minHeight = has ? "" : "120px";
    afterPick.forEach((el) => (el.hidden = !has));
    [submitBtn, cancelBtn, caption, input].forEach((el) => (el.disabled = pending));
    submitBtn.textContent = pending ? "glazing…" : submitLabel;
  };
  const select = (f: File) => {
    if (url) URL.revokeObjectURL(url);
    url = URL.createObjectURL(f);
    previewImg.src = url;
    file = f;
    showError(null);
    render();
  };
  const reset = () => {
    if (url) URL.revokeObjectURL(url);
    url = null;
    file = null;
    previewImg.removeAttribute("src");
    caption.value = "";
    input.value = "";
    showError(null);
    render();
  };

  drop.addEventListener("click", () => !pending && input.click());
  drop.addEventListener("keydown", (e) => {
    if ((e.key === "Enter" || e.key === " ") && !pending) {
      e.preventDefault();
      input.click();
    }
  });
  drop.addEventListener("dragover", (e) => {
    e.preventDefault();
    setDragging(true);
  });
  drop.addEventListener("dragleave", (e) => {
    e.preventDefault();
    setDragging(false);
  });
  drop.addEventListener("drop", (e) => {
    e.preventDefault();
    setDragging(false);
    const f = e.dataTransfer?.files?.[0];
    if (f) select(f);
  });
  input.addEventListener("change", () => {
    const f = input.files?.[0];
    if (f) select(f);
  });
  cancelBtn.addEventListener("click", reset);

  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!file || pending) return;
    if (file.size > MAX_BYTES) {
      showError("that photo's a bit chunky — 5MB max!");
      return;
    }
    pending = true;
    showError(null);
    render();
    try {
      const fd = new FormData();
      fd.append("file", file);
      fd.append("meetupId", meetupId);
      if (caption.value.trim()) fd.append("caption", caption.value.trim());
      const res = await fetch("/api/upload", { method: "POST", body: fd });
      const json = await res.json().catch(() => ({}));
      if (!res.ok) {
        if (res.status === 413) showError("that photo's a bit chunky — 5MB max!");
        else if (res.status === 415) showError("only jpeg, png, and webp photos please!");
        else showError((json as { error?: string }).error ?? "something went wrong, try again?");
        return;
      }
      reset();
      window.location.reload();
    } catch {
      showError("couldn't upload — check your connection and try again");
    } finally {
      pending = false;
      render();
    }
  });
  render();
}

// ── Week grid ───────────────────────────────────────────────────────────────

const GRID_START_HOUR = 7;
const GRID_END_HOUR = 23;

function setupWeekGrid() {
  document.querySelectorAll<HTMLElement>("[data-new-meetup]").forEach((overlay) => {
    overlay.addEventListener("click", (e) => {
      if ((e.target as HTMLElement).closest("[data-meetup-block]")) return;
      const rect = overlay.getBoundingClientRect();
      const fraction = Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height));
      const hour = Math.floor((fraction * (GRID_END_HOUR - GRID_START_HOUR) * 60) / 60) + GRID_START_HOUR;
      const h = Math.max(GRID_START_HOUR, Math.min(GRID_END_HOUR - 1, hour));
      window.location.href = `/meetups/new?date=${overlay.dataset.newMeetup}&time=${String(h).padStart(2, "0")}:00`;
    });
  });
  const scroller = document.getElementById("week-grid-scroll");
  const col = Number(scroller?.dataset.todayCol ?? -1);
  if (scroller && col >= 0) {
    // gutter 52px, columns at least 130px: roughly centre today
    scroller.scrollLeft = Math.max(0, 52 + col * 130 - scroller.clientWidth / 2 + 65);
  }
}

onReady(() => {
  guardForms();
  document.querySelectorAll<HTMLFormElement>("form[data-uploader]").forEach(setupUploader);
  setupWeekGrid();
});
