/* ==========================================================================
   Omen — Safe 1-Key Chat QoL Macros
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createToolsMacros = function createToolsMacros(ctx) {
    let chatMacrosDraft = [];
    let chatMacrosLoading = false;
    let chatMacrosError = "";

    async function fetchChatMacros() {
      if (!ctx.isLocalBridge) {
        chatMacrosLoading = false;
        chatMacrosError = "Local Omen bridge offline — start the desktop app to configure 1-Key Chat QoL Macros.";
        renderChatMacros();
        return;
      }
      chatMacrosLoading = true;
      chatMacrosError = "";
      renderChatMacros();
      try {
        const res = await (await ctx.apiFetch("/api/macros", { cache: "no-store" })).json();
        if (res && res.ok && Array.isArray(res.macros)) {
          chatMacrosDraft = res.macros.map(m => ({ ...m }));
          chatMacrosError = "";
        } else {
          chatMacrosError = (res && res.error) || "Could not load 1-Key Chat QoL Macros.";
        }
      } catch (e) {
        chatMacrosError = `Could not reach Chat Macros service (${e && e.message ? e.message : "offline"}).`;
      } finally {
        chatMacrosLoading = false;
        renderChatMacros();
      }
    }

    function renderChatMacros() {
      const root = document.getElementById("chatMacrosRoot");
      if (!root) return;
      if (!chatMacrosDraft.length) {
        if (chatMacrosError) {
          root.innerHTML = `<div class="omen-inline-err">
            <span>${ctx.ico("warn")} ${ctx.escHtml(chatMacrosError)}</span>
            <button id="chatMacrosRetryBtn" type="button" class="btn btn-sm">Retry</button>
          </div>`;
          const rb = document.getElementById("chatMacrosRetryBtn");
          if (rb) rb.onclick = () => fetchChatMacros();
        } else if (chatMacrosLoading) {
          root.innerHTML = ctx.renderSkeletonRows(3, "omen-skeleton-row");
        } else {
          root.innerHTML = `<div class="omen-empty-state"><span>No 1-Key Chat QoL Macros loaded yet.</span><button id="chatMacrosRetryBtn" type="button" class="btn btn-sm">Load Macros</button></div>`;
          const rb = document.getElementById("chatMacrosRetryBtn");
          if (rb) rb.onclick = () => fetchChatMacros();
        }
        return;
      }
      root.innerHTML = `
        <div class="dim" style="font-size:10.5px;margin-bottom:6px;">
          Bound ONLY while Path of Exile 2 is focused · 1 keypress = 1 command (≥600ms cooldown). Placeholders: <code>{char}</code>, <code>{last_whisper}</code>, <code>{zone}</code>.
        </div>
        ${chatMacrosError ? `<div class="omen-inline-err mb-8"><span>${ctx.ico("warn")} ${ctx.escHtml(chatMacrosError)}</span></div>` : ""}
        <div style="display:flex;flex-direction:column;gap:5px;">
          ${chatMacrosDraft.map((m, idx) => `
            <div class="subbox" style="display:grid;grid-template-columns:22px 76px minmax(90px,0.8fr) minmax(150px,1.5fr) 52px;gap:6px;align-items:center;padding:5px 7px;">
              <input type="checkbox" class="macro-en" data-midx="${idx}" ${m.enabled ? "checked" : ""} title="Enable/Disable macro" />
              <input type="text" class="macro-key" data-midx="${idx}" value="${ctx.escHtml(m.hotkey || "")}" placeholder="Alt+3" style="padding:3px 5px;font-size:11px;font-family:var(--mono);" aria-label="Macro hotkey" />
              <input type="text" class="macro-lbl" data-midx="${idx}" value="${ctx.escHtml(m.label || "")}" placeholder="Label" style="padding:3px 5px;font-size:11px;" aria-label="Macro label" />
              <input type="text" class="macro-tpl" data-midx="${idx}" value="${ctx.escHtml(m.template || "")}" placeholder="/remaining or @{last_whisper} ..." style="padding:3px 5px;font-size:11px;font-family:var(--mono);" aria-label="Macro command template" />
              <button type="button" class="btn btn-sm btn-ghost macro-test-btn" data-midx="${idx}" title="Test/Run this 1-line command in PoE 2">Test</button>
            </div>
          `).join("")}
        </div>
        <div style="display:flex;justify-content:flex-end;gap:6px;margin-top:8px;">
          <button id="saveChatMacrosBtn" type="button" class="btn btn-sm btn-brass">Save Macros</button>
        </div>
      `;
      root.querySelectorAll(".macro-en").forEach(el => { el.onchange = () => { chatMacrosDraft[Number(el.dataset.midx)].enabled = el.checked; }; });
      root.querySelectorAll(".macro-key").forEach(el => { el.oninput = () => { chatMacrosDraft[Number(el.dataset.midx)].hotkey = el.value.trim(); }; });
      root.querySelectorAll(".macro-lbl").forEach(el => { el.oninput = () => { chatMacrosDraft[Number(el.dataset.midx)].label = el.value; }; });
      root.querySelectorAll(".macro-tpl").forEach(el => { el.oninput = () => { chatMacrosDraft[Number(el.dataset.midx)].template = el.value; }; });
      root.querySelectorAll(".macro-test-btn").forEach(b => {
        b.onclick = async () => {
          const idx = Number(b.dataset.midx);
          const res = await ctx.apiFetch("/api/macros/trigger", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ slotIndex: idx })
          }).then(r => r.json()).catch(() => null);
          if (res && res.ok) ctx.showToast(`Sent macro: ${res.sent || chatMacrosDraft[idx].template}`);
          else ctx.showToast((res && res.error) || "Focus PoE 2 or save macro first");
        };
      });
      const saveBtn = document.getElementById("saveChatMacrosBtn");
      if (saveBtn) {
        saveBtn.onclick = async () => {
          saveBtn.disabled = true;
          try {
            const res = await (await ctx.apiFetch("/api/macros", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ macros: chatMacrosDraft })
            })).json();
            if (res && res.ok) {
              chatMacrosError = "";
              if (Array.isArray(res.macros)) chatMacrosDraft = res.macros;
              renderChatMacros();
              ctx.showToast(`Saved Chat QoL Macros (${res.activeBindings || 0} active bindings)!`);
            } else {
              chatMacrosError = (res && res.error) || "Macro validation failed";
              renderChatMacros();
            }
          } finally {
            saveBtn.disabled = false;
          }
        };
      }
    }

    return {
      fetchChatMacros,
      renderChatMacros
    };
  };
})();
