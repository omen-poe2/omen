/* ==========================================================================
   Omen — Unified Multi-Stage Switcher (Target Build & My Character)
   Renders 1-click segmented brass pills for 2-4 stages, styled select for >4
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  function defaultEsc(s) {
    return String(s ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function normalizeStageKey(t) {
    return String(t || "").trim().toLowerCase().replace(/[^a-z0-9]+/g, " ").trim();
  }

  function shortStageLabel(raw, maxLen = 18) {
    const s = String(raw || "").trim();
    if (!s || s.length <= maxLen) return s;
    return `${s.slice(0, maxLen - 1).trimEnd()}…`;
  }

  function findStageMatch(list, anchorTitle, anchorIdx = -1, anchorTotal = 0) {
    if (!Array.isArray(list) || list.length <= 1) return null;
    const key = normalizeStageKey(anchorTitle);
    if (key) {
      const exact = list.find(x => normalizeStageKey(x && x.title) === key);
      if (exact) return exact;
      const partial = list.find(x => {
        const xk = normalizeStageKey(x && x.title);
        return xk && (xk.includes(key) || key.includes(xk));
      });
      if (partial) return partial;
    }
    if (anchorIdx >= 0 && anchorTotal > 0 && list.length === anchorTotal && anchorIdx < list.length) {
      return list[anchorIdx];
    }
    return null;
  }

  function hasMultiStage(container, kind = "any") {
    if (!container || typeof container !== "object") return false;
    const specs = Array.isArray(container.specs) ? container.specs : [];
    const skillSets = Array.isArray(container.skillSets) ? container.skillSets : [];
    const itemSets = Array.isArray(container.itemSets) ? container.itemSets : [];
    if (kind === "spec") return specs.length > 1;
    if (kind === "skillSet") return skillSets.length > 1;
    if (kind === "itemSet") return itemSets.length > 1;
    return specs.length > 1 || skillSets.length > 1 || itemSets.length > 1;
  }

  function extractStageOptions(container, kind = "spec", fallbackAny = false) {
    if (!container || typeof container !== "object") {
      return { kind: kind === "auto" ? "spec" : kind, items: [], activeValue: "" };
    }
    const specs = Array.isArray(container.specs) ? container.specs : [];
    const skillSets = Array.isArray(container.skillSets) ? container.skillSets : [];
    const itemSets = Array.isArray(container.itemSets) ? container.itemSets : [];

    let resolvedKind = kind;
    if (resolvedKind === "auto") {
      if (specs.length > 1) resolvedKind = "spec";
      else if (skillSets.length > 1) resolvedKind = "skillSet";
      else if (itemSets.length > 1) resolvedKind = "itemSet";
      else resolvedKind = "spec";
    } else if (fallbackAny) {
      const counts = { spec: specs.length, skillSet: skillSets.length, itemSet: itemSets.length };
      if ((counts[resolvedKind] || 0) <= 1) {
        if (specs.length > 1) resolvedKind = "spec";
        else if (skillSets.length > 1) resolvedKind = "skillSet";
        else if (itemSets.length > 1) resolvedKind = "itemSet";
      }
    }

    if (resolvedKind === "skillSet") {
      const items = skillSets.map((ss, i) => ({
        value: String(ss && ss.id != null ? ss.id : (i + 1)),
        label: String((ss && ss.title) || `Skill Set ${i + 1}`).trim(),
        title: String((ss && ss.title) || `Skill Set ${i + 1}`).trim()
      }));
      const rawActive = container.activeSkillSetId != null ? String(container.activeSkillSetId) : "";
      const activeValue = items.some(x => x.value === rawActive) ? rawActive : (items[0] ? items[0].value : "");
      return { kind: "skillSet", items, activeValue };
    }

    if (resolvedKind === "itemSet") {
      const items = itemSets.map((is, i) => ({
        value: String(is && is.id != null ? is.id : (i + 1)),
        label: String((is && is.title) || `Gear Set ${i + 1}`).trim(),
        title: String((is && is.title) || `Gear Set ${i + 1}`).trim()
      }));
      const rawActive = container.activeItemSetId != null ? String(container.activeItemSetId) : "";
      const activeValue = items.some(x => x.value === rawActive) ? rawActive : (items[0] ? items[0].value : "");
      return { kind: "itemSet", items, activeValue };
    }

    const items = specs.map((sp, i) => {
      const idx = sp && sp.index != null ? Number(sp.index) : (i + 1);
      const title = String((sp && sp.title) || `Tree ${i + 1}`).trim();
      const nodeCount = Number(sp && sp.nodeCount != null ? sp.nodeCount : (Array.isArray(sp && sp.nodes) ? sp.nodes.length : 0));
      return {
        value: String(idx),
        label: title,
        title: nodeCount > 0 ? `${title} (${nodeCount} passives)` : title,
        nodeCount
      };
    });
    const rawActive = container.activeSpecIndex != null ? String(container.activeSpecIndex) : "";
    const activeValue = items.some(x => x.value === rawActive) ? rawActive : (items[0] ? items[0].value : "");
    return { kind: "spec", items, activeValue };
  }

  function renderControlHtml(opts = {}, escFn = defaultEsc) {
    const esc = typeof escFn === "function" ? escFn : defaultEsc;
    const items = Array.isArray(opts.items) ? opts.items : [];
    if (items.length <= 1) return "";

    const scope = opts.scope === "character" ? "character" : "target";
    const kind = opts.kind || "spec";
    const activeValue = String(opts.activeValue != null ? opts.activeValue : (items[0] ? items[0].value : ""));
    const label = opts.label ? String(opts.label) : "";
    const compact = Boolean(opts.compact);
    const idAttr = opts.id ? ` id="${esc(opts.id)}"` : "";
    const ariaLabel = opts.ariaLabel || (scope === "character" ? "Select character build stage" : "Select target build stage");
    const scopeCls = scope === "character" ? "is-char" : "is-target";
    const compactCls = compact ? " is-compact" : "";
    const labelHtml = label ? `<span class="target-stage-lbl">${esc(label)}</span>` : "";

    if (items.length <= 4) {
      const maxLen = compact ? 15 : 20;
      return `<div class="stage-switcher-wrap ${scopeCls}${compactCls}">
        ${labelHtml}
        <div${idAttr} class="seg-group stage-pill-group" role="tablist" aria-label="${esc(ariaLabel)}" data-stage-scope="${esc(scope)}" data-stage-kind="${esc(kind)}">
          ${items.map(it => {
            const val = String(it.value);
            const isActive = val === activeValue;
            const fullTitle = String(it.title || it.label || val);
            const pillText = shortStageLabel(it.label || val, maxLen);
            return `<button type="button" class="seg-btn stage-pill${isActive ? " active" : ""}" role="tab" aria-selected="${isActive ? "true" : "false"}" data-stage-scope="${esc(scope)}" data-stage-kind="${esc(kind)}" data-stage-val="${esc(val)}" title="${esc(fullTitle)}">${esc(pillText)}</button>`;
          }).join("")}
        </div>
      </div>`;
    }

    return `<div class="stage-switcher-wrap ${scopeCls}${compactCls}">
      ${labelHtml}
      <select${idAttr} class="pob-cfg-select target-stage-select stage-select" aria-label="${esc(ariaLabel)}" title="${esc(ariaLabel)}" data-stage-scope="${esc(scope)}" data-stage-kind="${esc(kind)}">
        ${items.map(it => {
          const val = String(it.value);
          const isActive = val === activeValue;
          return `<option value="${esc(val)}"${isActive ? " selected" : ""}>${esc(it.label || val)}</option>`;
        }).join("")}
      </select>
    </div>`;
  }

  function renderTargetHtml(ctx, opts = {}) {
    const intel = ctx && typeof ctx.getActiveTargetIntel === "function" ? ctx.getActiveTargetIntel() : null;
    if (!intel) return "";
    const extracted = extractStageOptions(intel, opts.kind || "spec", Boolean(opts.fallbackAny));
    if (extracted.items.length <= 1) return "";
    return renderControlHtml({
      scope: "target",
      kind: extracted.kind,
      items: extracted.items,
      activeValue: extracted.activeValue,
      label: opts.label || "",
      ariaLabel: opts.ariaLabel || "Select target build stage",
      compact: Boolean(opts.compact),
      id: opts.id || ""
    }, ctx && ctx.escHtml);
  }

  function renderCharacterHtml(ctx, opts = {}) {
    const pob = ctx && ctx.pobImportState ? ctx.pobImportState : null;
    if (!pob) return "";
    const extracted = extractStageOptions(pob, opts.kind || "spec", Boolean(opts.fallbackAny));
    if (extracted.items.length <= 1) return "";
    return renderControlHtml({
      scope: "character",
      kind: extracted.kind,
      items: extracted.items,
      activeValue: extracted.activeValue,
      label: opts.label || "",
      ariaLabel: opts.ariaLabel || "Select character build stage",
      compact: Boolean(opts.compact),
      id: opts.id || ""
    }, ctx && ctx.escHtml);
  }

  function buildStagePayload(kind, val, syncAll = true) {
    const payload = { syncAll: Boolean(syncAll) };
    if (kind === "skillSet") payload.skillSetId = String(val);
    else if (kind === "itemSet") payload.itemSetId = String(val);
    else payload.specIndex = Number(val);
    return payload;
  }

  function wire(rootEl, ctx, opts = {}) {
    if (!rootEl || typeof rootEl.querySelectorAll !== "function") return;
    const syncAll = opts.syncAll !== false;
    const dispatch = (scope, kind, val) => {
      const payload = buildStagePayload(kind, val, syncAll);
      if (typeof opts.onSelect === "function") {
        opts.onSelect({ scope, kind, value: val, payload });
        return;
      }
      if (scope === "character") {
        if (ctx && typeof ctx.selectCharacterStage === "function") {
          ctx.selectCharacterStage(payload);
        }
      } else {
        if (ctx && typeof ctx.selectTargetStage === "function") {
          ctx.selectTargetStage(payload);
        }
      }
    };

    rootEl.querySelectorAll("button.stage-pill[data-stage-scope][data-stage-kind]").forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        if (btn.classList.contains("active") && !opts.allowReselect) return;
        const scope = btn.dataset.stageScope || "target";
        const kind = btn.dataset.stageKind || "spec";
        const val = btn.dataset.stageVal;
        if (val == null) return;
        dispatch(scope, kind, val);
      };
    });

    rootEl.querySelectorAll("select.stage-select[data-stage-scope][data-stage-kind]").forEach(sel => {
      sel.onchange = () => {
        const scope = sel.dataset.stageScope || "target";
        const kind = sel.dataset.stageKind || "spec";
        dispatch(scope, kind, sel.value);
      };
    });
  }

  window.OmenModules.stageSwitcher = {
    normalizeStageKey,
    findStageMatch,
    hasMultiStage,
    extractStageOptions,
    renderControlHtml,
    renderTargetHtml,
    renderCharacterHtml,
    wire
  };
})();
