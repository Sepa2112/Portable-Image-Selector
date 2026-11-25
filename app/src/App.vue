<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import {
  closeExportDialog,
  confirmExport,
  counts,
  currentId,
  currentPhoto,
  exportDest,
  exportableCount,
  exportMode,
  exportOverwrite,
  filter,
  filteredPhotos,
  folderLabel,
  loadError,
  loaded,
  markStatus,
  photoMeta,
  minStars,
  openExportDialog,
  pickExportDest,
  pickFolder,
  previewError,
  handlePreviewError,
  handlePreviewLoad,
  selectPhoto,
  setFilter,
  setStars,
  showExportDialog,
  step,
  theme,
  toast,
  toggleTheme,
  undo,
} from "./store";
import type { FilterKey } from "./types";

const filters: { key: FilterKey; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "pending", label: "未定" },
  { key: "keep", label: "保留" },
  { key: "reject", label: "丢弃" },
];

const statusText = computed(() => {
  const p = currentPhoto.value;
  if (!p?.name) return "未打开";
  if (p.status === "keep") return `已保留${p.stars ? " · ★" + p.stars : ""}`;
  if (p.status === "reject") return "已丢弃";
  return "未定";
});

// Preview view: 1 = fit-to-window; wheel zooms, left-drag pans (clamped).
const viewScale = ref(1);
const panX = ref(0);
const panY = ref(0);
const stageEl = ref<HTMLElement | null>(null);
const imgEl = ref<HTMLImageElement | null>(null);
let dragging = false;
let lastX = 0;
let lastY = 0;

const canPan = computed(() => viewScale.value > 1.01);

function resetView() {
  viewScale.value = 1;
  panX.value = 0;
  panY.value = 0;
}

function onImgLoad() {
  handlePreviewLoad();
  clampPan();
}

/** Max pan so the scaled photo always covers the preview stage. */
function clampPan() {
  const stage = stageEl.value;
  const img = imgEl.value;
  if (!stage || !img || !img.naturalWidth || !img.naturalHeight) {
    panX.value = 0;
    panY.value = 0;
    return;
  }
  const sw = stage.clientWidth;
  const sh = stage.clientHeight;
  const fit = Math.min(sw / img.naturalWidth, sh / img.naturalHeight);
  const dispW = img.naturalWidth * fit * viewScale.value;
  const dispH = img.naturalHeight * fit * viewScale.value;
  const maxX = Math.max(0, (dispW - sw) / 2);
  const maxY = Math.max(0, (dispH - sh) / 2);
  panX.value = Math.max(-maxX, Math.min(maxX, panX.value));
  panY.value = Math.max(-maxY, Math.min(maxY, panY.value));
}

function onWheel(e: WheelEvent) {
  e.preventDefault();
  const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
  viewScale.value = Math.min(8, Math.max(1, viewScale.value * factor));
  if (viewScale.value <= 1.01) {
    resetView();
    return;
  }
  clampPan();
}

function onPointerDown(e: PointerEvent) {
  if (e.button !== 0 || !canPan.value) return;
  dragging = true;
  lastX = e.clientX;
  lastY = e.clientY;
  (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
}

function onPointerMove(e: PointerEvent) {
  if (!dragging || !canPan.value) return;
  panX.value += e.clientX - lastX;
  panY.value += e.clientY - lastY;
  lastX = e.clientX;
  lastY = e.clientY;
  clampPan();
}

function onPointerUp(e: PointerEvent) {
  dragging = false;
  (e.currentTarget as HTMLElement).releasePointerCapture?.(e.pointerId);
}

function onKey(e: KeyboardEvent) {
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
  const k = e.key.toLowerCase();

  if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
    e.preventDefault();
    step(-1);
    return;
  }
  if (e.key === "ArrowRight" || e.key === "ArrowDown") {
    e.preventDefault();
    step(1);
    return;
  }
  if (k === "s") {
    e.preventDefault();
    markStatus("keep");
    return;
  }
  if (k === "x") {
    e.preventDefault();
    markStatus("reject");
    return;
  }
  if (k === "r") {
    e.preventDefault();
    markStatus("pending");
    return;
  }
  if (k === "u") {
    e.preventDefault();
    undo();
    return;
  }
  if (e.key === "Escape") {
    e.preventDefault();
    closeExportDialog();
    return;
  }
  if (k === " ") {
    e.preventDefault();
    // Space: fit ↔ 200%
    if (viewScale.value > 1.01) {
      resetView();
    } else {
      viewScale.value = 2;
    }
    return;
  }
  if (k === "f") {
    e.preventDefault();
    resetView();
    return;
  }
  if (k === "enter") {
    e.preventDefault();
    openExportDialog();
    return;
  }
  if (k >= "1" && k <= "5") {
    e.preventDefault();
    setStars(Number(k));
    return;
  }
  if (k === "0") {
    e.preventDefault();
    setStars(0);
  }
}

onMounted(() => {
  window.addEventListener("keydown", onKey);
  document.documentElement.dataset.theme = theme.value;
});
onUnmounted(() => window.removeEventListener("keydown", onKey));

watch(theme, (t) => {
  document.documentElement.dataset.theme = t;
});

// Keep the current row visible in the left list without scrolling the window.
watch(currentId, async () => {
  resetView();
  await nextTick();
  const list = document.getElementById("file-list");
  const el = list?.querySelector(".row.selected") as HTMLElement | null;
  if (!list || !el) return;
  const top = el.offsetTop - list.clientHeight / 2 + el.clientHeight / 2;
  list.scrollTop = Math.max(0, top);
});
</script>

<template>
  <div class="app">
    <header>
      <div class="left-cluster">
        <div class="title">ImageSelector</div>
        <div class="sub">{{ folderLabel }} · {{ counts.total }} 张<span v-if="loadError" class="err"> · {{ loadError }}</span></div>
      </div>
      <div class="right-cluster">
        <button class="btn-ghost" @click="pickFolder">打开文件夹…</button>
        <button
          class="theme-switch"
          :class="{ light: theme === 'light' }"
          @click="toggleTheme"
          :aria-label="theme === 'dark' ? '切换到浅色' : '切换到深色'"
        >
          <span class="theme-track">
            <span class="theme-knob">
              <span class="theme-icon" v-if="theme === 'light'">☀</span>
              <span class="theme-icon" v-else>☽</span>
            </span>
          </span>
        </button>
        <div class="seg" role="tablist">
          <button
            v-for="f in filters"
            :key="f.key"
            role="tab"
            :class="{ active: filter === f.key }"
            @click="setFilter(f.key)"
          >
            {{ f.label }}
          </button>
        </div>
        <button class="btn-primary" :disabled="counts.keep === 0" @click="openExportDialog">
          导出选中 <span class="n">{{ counts.keep }}</span>
        </button>
      </div>
    </header>

    <aside class="sheet">
      <div class="sheet-head">
        <span>文件列表</span>
        <span>{{ counts.keep }} 保留 · {{ counts.reject }} 弃</span>
      </div>
      <div class="list" id="file-list">
        <div
          v-for="p in filteredPhotos"
          :key="p.id"
          class="row"
          :class="{ selected: p.id === currentPhoto.id }"
          :data-id="p.id"
          @click="selectPhoto(p.id)"
        >
          <span class="dot" :class="p.status"></span>
          <span class="name" :title="p.name">{{ p.name }}</span>
          <span v-if="p.stars > 0" class="stars-sm">★{{ p.stars }}</span>
          <span class="flag">{{ p.status === "keep" ? "K" : p.status === "reject" ? "X" : "" }}</span>
        </div>
      </div>
    </aside>

    <main class="main">
      <div class="preview">
        <div
          class="status-pill"
          :class="[currentPhoto.status, { show: currentPhoto.status !== 'pending' }]"
        >
          <span class="dot"></span>
          <span>{{ statusText }}</span>
        </div>
        <div
          ref="stageEl"
          class="preview-stage"
          :class="{ dragging, 'can-pan': canPan }"
          @wheel="onWheel"
          @pointerdown="onPointerDown"
          @pointermove="onPointerMove"
          @pointerup="onPointerUp"
          @pointercancel="onPointerUp"
          @dblclick="resetView"
        >
          <img
            v-if="currentPhoto.src && !previewError"
            ref="imgEl"
            :src="currentPhoto.src"
            :alt="currentPhoto.name"
            draggable="false"
            @load="onImgLoad"
            @error="handlePreviewError"
            :style="{
              transform: `translate(${panX}px, ${panY}px) scale(${viewScale})`,
            }"
          />
          <div v-else-if="previewError" class="empty">无法预览该图片</div>
          <div v-else class="empty">{{ !loaded ? "打开文件夹开始挑选" : counts.total === 0 ? "文件夹里没有图片" : "当前分类暂无图片" }}</div>
        </div>
        <div class="toast" :class="{ show: !!toast }">{{ toast }}</div>
      </div>
      <div class="meta-bar" title="照片信息">
        <div class="seg-item">
          <div class="label">尺寸</div>
          <div class="value">{{ photoMeta.size }}</div>
        </div>
        <div class="seg-item">
          <div class="label">ISO</div>
          <div class="value">{{ photoMeta.iso }}</div>
        </div>
        <div class="seg-item">
          <div class="label">快门</div>
          <div class="value">{{ photoMeta.shutter }}</div>
        </div>
        <div class="seg-item">
          <div class="label">光圈</div>
          <div class="value">{{ photoMeta.aperture }}</div>
        </div>
        <div class="seg-item">
          <div class="label">曝光</div>
          <div class="value">{{ photoMeta.exposure }}</div>
        </div>
        <div class="seg-item">
          <div class="label">焦距</div>
          <div class="value">{{ photoMeta.focal }}</div>
        </div>
        <div class="seg-item lens" :title="photoMeta.lens">
          <div class="label">镜头</div>
          <div class="value">{{ photoMeta.lens }}</div>
        </div>
      </div>
      <div class="strip">
        <div
          v-for="p in filteredPhotos"
          :key="p.id"
          class="thumb"
          :class="{ current: p.id === currentPhoto.id }"
          @click="selectPhoto(p.id)"
        >
          <img :src="p.src" alt="" draggable="false" />
          <span v-if="p.status === 'keep'" class="mini-k"></span>
          <span v-else-if="p.status === 'reject'" class="mini-x"></span>
          <span class="tag">{{ p.name.replace("IMG_", "").replace(".CR3", "") }}</span>
        </div>
      </div>
    </main>

    <footer>
      <div class="legend">
        <span><kbd>←</kbd><kbd>→</kbd><kbd>↑</kbd><kbd>↓</kbd> 翻图</span>
        <span><kbd>S</kbd> 保留</span>
        <span><kbd>X</kbd> 丢弃</span>
        <span><kbd>R</kbd> 重置未定</span>
        <span><kbd>U</kbd> 撤销</span>
        <span><kbd>滚轮</kbd> 缩放</span>
        <span><kbd>拖拽</kbd> 平移</span>
        <span><kbd>F</kbd> 复位</span>
        <span><kbd>1</kbd>–<kbd>5</kbd> 星级</span>
        <span><kbd>Enter</kbd> 导出选项</span>
      </div>
      <div class="stars">
        <button
          v-for="n in 5"
          :key="n"
          :class="{ on: n <= currentPhoto.stars }"
          @click="setStars(n)"
        >
          ★
        </button>
      </div>
      <div class="counts">
        未定 {{ counts.pending }} · 保留 {{ counts.keep }} · 丢弃 {{ counts.reject }} ·
        {{ currentPhoto.id || "—" }}/{{ counts.total }}
      </div>
    </footer>

    <div v-if="showExportDialog" class="modal-mask" @click.self="closeExportDialog">
      <div class="modal" role="dialog" aria-label="确认导出">
        <h2>确认导出</h2>
        <p class="hint">
          将处理 <strong>{{ exportableCount }}</strong> 张「保留」图片（可按星级过滤）。
          原文件夹不会被删除。
        </p>

        <label class="field">
          <span>方式</span>
          <div class="seg">
            <button
              type="button"
              :class="{ active: exportMode === 'copy' }"
              @click="exportMode = 'copy'"
            >
              复制
            </button>
            <button
              type="button"
              :class="{ active: exportMode === 'move' }"
              @click="exportMode = 'move'"
            >
              移动
            </button>
          </div>
        </label>

        <label class="field">
          <span>同名文件</span>
          <div class="seg">
            <button
              type="button"
              :class="{ active: !exportOverwrite }"
              @click="exportOverwrite = false"
            >
              不覆盖
            </button>
            <button
              type="button"
              :class="{ active: exportOverwrite }"
              @click="exportOverwrite = true"
            >
              覆盖
            </button>
          </div>
        </label>

        <label class="field">
          <span>最低星级</span>
          <select v-model.number="minStars">
            <option :value="0">不限</option>
            <option :value="1">≥ 1 星</option>
            <option :value="2">≥ 2 星</option>
            <option :value="3">≥ 3 星</option>
            <option :value="4">≥ 4 星</option>
            <option :value="5">仅 5 星</option>
          </select>
        </label>

        <label class="field">
          <span>导出到</span>
          <div class="dest-row">
            <input
              v-model="exportDest"
              type="text"
              placeholder="留空 = 当前目录下的 selected"
            />
            <button type="button" class="btn-ghost" @click="pickExportDest">
              选择文件夹…
            </button>
          </div>
        </label>

        <div class="actions">
          <button type="button" class="btn-ghost" @click="closeExportDialog">取消</button>
          <button
            type="button"
            class="btn-primary"
            :disabled="exportableCount === 0"
            @click="confirmExport"
          >
            确认{{ exportMode === "move" ? "移动" : "复制" }} {{ exportableCount }} 张
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style>
:root, [data-theme="dark"] {
  --bg: #14161a;
  --bg-header: #191c22;
  --bg-inset: #101216;
  --bg-viewer: #0e1014;
  --bg-surface: #161a21;
  --bg-modal: #1c212a;
  --bg-strip: #12151a;
  --bg-thumb: #1b1f26;
  --bg-toast: rgba(20, 22, 28, 0.92);
  --text: #e7e9ee;
  --text-muted: #8d94a1;
  --text-cool: #9aa1ad;
  --text-soft: #c5cad3;
  --text-key: #d5dae3;
  --text-hover: #d0d5dd;
  --text-label: #7f8794;
  --text-dim: #6b7280;
  --text-faint: #4b5260;
  --border: #262a32;
  --border-strong: #2c313a;
  --border-mid: #2a2f38;
  --border-strip: #23272f;
  --accent: #3b6fd4;
  --accent-hover: #4a7fe0;
  --accent-outline: #5b8def;
  --accent-bg: #243147;
  --hover-bg: #1a1f28;
  --seg-active: #2b3340;
  --keep: #22c55e;
  --keep-solid: #16a34a;
  --keep-bg: rgba(22, 163, 74, 0.15);
  --keep-text: #86efac;
  --keep-border: rgba(34, 197, 94, 0.35);
  --reject: #f43f5e;
  --reject-solid: #e11d48;
  --reject-bg: rgba(225, 29, 72, 0.12);
  --reject-text: #fda4af;
  --reject-border: rgba(225, 29, 72, 0.35);
  --star: #f5c542;
  --shadow: rgba(0, 0, 0, 0.45);
  --overlay: rgba(0, 0, 0, 0.55);
  --thumb-tag-bg: rgba(0, 0, 0, 0.65);
  --thumb-dot-border: rgba(0, 0, 0, 0.25);
  --chip-bg: rgba(255, 255, 255, 0.18);
  --dot-neutral: #4b5563;
  --tag-text: #d1d5db;
}

[data-theme="light"] {
  --bg: #f4f5f7;
  --bg-header: #ffffff;
  --bg-inset: #eceef2;
  --bg-viewer: #e4e7eb;
  --bg-surface: #ffffff;
  --bg-modal: #ffffff;
  --bg-strip: #eaecf0;
  --bg-thumb: #dfe3e8;
  --bg-toast: rgba(255, 255, 255, 0.94);
  --text: #1b1f27;
  --text-muted: #5f6672;
  --text-cool: #6b7280;
  --text-soft: #3f4652;
  --text-key: #2c313a;
  --text-hover: #374151;
  --text-label: #8b919c;
  --text-dim: #8b919c;
  --text-faint: #b0b6c0;
  --border: #d8dce3;
  --border-strong: #c3c9d2;
  --border-mid: #cdd2da;
  --border-strip: #d0d4db;
  --accent: #2f62c8;
  --accent-hover: #2554b5;
  --accent-outline: #2f62c8;
  --accent-bg: #dde6f8;
  --hover-bg: #e2e6ec;
  --seg-active: #ffffff;
  --keep: #16a34a;
  --keep-solid: #15803d;
  --keep-bg: rgba(22, 163, 74, 0.12);
  --keep-text: #15803d;
  --keep-border: rgba(22, 163, 74, 0.30);
  --reject: #e11d48;
  --reject-solid: #be123c;
  --reject-bg: rgba(225, 29, 72, 0.10);
  --reject-text: #be123c;
  --reject-border: rgba(225, 29, 72, 0.30);
  --star: #c9950c;
  --shadow: rgba(0, 0, 0, 0.18);
  --overlay: rgba(0, 0, 0, 0.35);
  --thumb-tag-bg: rgba(255, 255, 255, 0.8);
  --thumb-dot-border: rgba(0, 0, 0, 0.15);
  --chip-bg: rgba(0, 0, 0, 0.10);
  --dot-neutral: #9ca3af;
  --tag-text: #374151;
}

* {
  box-sizing: border-box;
  margin: 0;
  padding: 0;
}
html,
body,
#app {
  width: 100%;
  height: 100%;
  overflow: hidden;
  font-family: "Segoe UI", "PingFang SC", "Microsoft YaHei", system-ui, sans-serif;
  background: var(--bg);
  color: var(--text);
  user-select: none;
}
.app {
  width: 100%;
  height: 100%;
  display: grid;
  grid-template-columns: 300px 1fr;
  grid-template-rows: 56px 1fr 56px;
  background: var(--bg);
}
header {
  grid-column: 1 / -1;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 20px;
  background: var(--bg-header);
  border-bottom: 1px solid var(--border);
}
.left-cluster,
.right-cluster {
  display: flex;
  align-items: center;
  gap: 16px;
}
.title {
  font-size: 14px;
  font-weight: 650;
}
.sub {
  font-size: 12px;
  color: var(--text-muted);
  padding-left: 12px;
  border-left: 1px solid var(--border-strong);
  font-variant-numeric: tabular-nums;
}
.sub .err {
  color: var(--reject-text);
}
.seg {
  display: flex;
  background: var(--bg-inset);
  border: 1px solid var(--border-mid);
  border-radius: 10px;
  padding: 3px;
  gap: 2px;
}
.seg button {
  border: 0;
  background: transparent;
  color: var(--text-cool);
  font-size: 12px;
  padding: 6px 12px;
  border-radius: 7px;
  font-family: inherit;
  cursor: pointer;
}
.seg button:hover {
  color: var(--text-hover);
}
.seg button.active {
  background: var(--seg-active);
  color: var(--text);
  font-weight: 600;
}
.btn-ghost {
  height: 34px;
  padding: 0 12px;
  border-radius: 9px;
  background: transparent;
  border: 1px solid var(--border-strong);
  color: var(--text-soft);
  font-size: 13px;
  font-family: inherit;
  cursor: pointer;
}
.btn-ghost:hover {
  border-color: var(--accent-outline);
  color: var(--text);
}

/* Theme toggle slider */
.theme-switch {
  border: 0;
  background: transparent;
  padding: 4px;
  cursor: pointer;
  display: flex;
  align-items: center;
}
.theme-track {
  position: relative;
  width: 42px;
  height: 22px;
  border-radius: 999px;
  background: var(--border-strong);
  display: flex;
  align-items: center;
  transition: background 0.25s ease;
}
.theme-knob {
  position: absolute;
  left: 2px;
  top: 2px;
  width: 18px;
  height: 18px;
  border-radius: 50%;
  background: var(--text);
  transition: transform 0.25s ease;
  z-index: 1;
  display: flex;
  align-items: center;
  justify-content: center;
}
.theme-switch.light .theme-knob {
  transform: translateX(20px);
}
.theme-icon {
  font-size: 13px;
  line-height: 1;
  color: var(--bg);
  pointer-events: none;
}

.btn-primary {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  height: 34px;
  padding: 0 14px;
  border-radius: 9px;
  background: var(--accent);
  color: white;
  font-size: 13px;
  font-weight: 600;
  border: 0;
  cursor: pointer;
  font-family: inherit;
}
.btn-primary:hover:not(:disabled) {
  background: var(--accent-hover);
}
.btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.btn-primary .n {
  background: var(--chip-bg);
  border-radius: 5px;
  padding: 1px 6px;
  font-size: 11px;
}
.sheet {
  grid-row: 2;
  grid-column: 1;
  overflow: hidden;
  background: var(--bg-inset);
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
}
.sheet-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 14px 8px;
  font-size: 11px;
  color: var(--text-label);
  letter-spacing: 0.06em;
  text-transform: uppercase;
  font-weight: 600;
  flex: 0 0 auto;
}
.list {
  flex: 1;
  overflow-y: auto;
  padding: 0 8px 12px;
}
.list::-webkit-scrollbar {
  width: 8px;
}
.list::-webkit-scrollbar-thumb {
  background: var(--border-mid);
  border-radius: 999px;
}
.row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border-radius: 8px;
  cursor: pointer;
  font-size: 12px;
  color: var(--text-soft);
}
.row:hover {
  background: var(--hover-bg);
}
.row.selected {
  background: var(--accent-bg);
  color: var(--text);
  outline: 1px solid var(--accent-outline);
}
.row .dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: 0 0 auto;
  background: var(--dot-neutral);
}
.row .dot.keep {
  background: var(--keep);
}
.row .dot.reject {
  background: var(--reject);
}
.row .name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row .stars-sm {
  color: var(--star);
  flex: 0 0 auto;
  font-size: 11px;
}
.row .flag {
  width: 14px;
  flex: 0 0 auto;
  text-align: center;
  font-weight: 700;
  font-size: 11px;
  color: var(--text-muted);
}
.main {
  grid-row: 2;
  grid-column: 2;
  display: grid;
  grid-template-rows: 1fr auto 110px;
  min-width: 0;
  min-height: 0;
  height: 100%;
  background: var(--bg-viewer);
  overflow: hidden;
}
.preview {
  position: relative;
  min-height: 0;
  min-width: 0;
  padding: 28px 36px 12px;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  background: var(--bg-viewer);
}
.preview-stage {
  position: relative;
  flex: 1 1 auto;
  width: 100%;
  height: 100%;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
  cursor: default;
  touch-action: none;
}
.preview-stage.can-pan {
  cursor: grab;
}
.preview-stage.can-pan.dragging {
  cursor: grabbing;
}
.preview-stage img {
  position: absolute;
  left: 0;
  top: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
  object-position: center center;
  border-radius: 3px;
  box-shadow: 0 18px 50px rgba(0, 0, 0,0.45);
  display: block;
  user-select: none;
  -webkit-user-drag: none;
  will-change: transform;
}
.preview .empty {
  color: var(--text-dim);
  font-size: 15px;
  letter-spacing: 0.02em;
}
.status-pill {
  position: absolute;
  top: 24px;
  right: 36px;
  display: none;
  align-items: center;
  gap: 8px;
  padding: 8px 12px;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 600;
  border: 1px solid transparent;
}
.status-pill.show {
  display: flex;
}
.status-pill.keep {
  background: var(--keep-bg);
  border-color: var(--keep-border);
  color: var(--keep-text);
}
.status-pill.reject {
  background: var(--reject-bg);
  border-color: var(--reject-border);
  color: var(--reject-text);
}
.status-pill .dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
}
.status-pill.keep .dot {
  background: var(--keep);
}
.status-pill.reject .dot {
  background: var(--reject);
}
.toast {
  position: absolute;
  left: 50%;
  bottom: 28px;
  transform: translateX(-50%) translateY(12px);
  opacity: 0;
  pointer-events: none;
  padding: 10px 16px;
  border-radius: 10px;
  background: var(--bg-toast);
  border: 1px solid var(--border-strong);
  color: var(--text);
  font-size: 13px;
  transition:
    opacity 0.2s ease,
    transform 0.2s ease;
  z-index: 20;
}
.toast.show {
  opacity: 1;
  transform: translateX(-50%) translateY(0);
}
.strip {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 28px;
  overflow-x: auto;
  overflow-y: hidden;
  border-top: 1px solid var(--border-strip);
  background: var(--bg-strip);
}
.strip::-webkit-scrollbar {
  height: 6px;
}
.strip::-webkit-scrollbar-thumb {
  background: var(--border-mid);
  border-radius: 999px;
}
.thumb {
  position: relative;
  width: 108px;
  height: 80px;
  border-radius: 5px;
  overflow: hidden;
  flex: 0 0 auto;
  background: var(--bg-thumb);
  cursor: pointer;
}
.thumb img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  display: block;
  pointer-events: none;
  background: var(--bg-thumb);
}
.thumb.current {
  outline: 2px solid var(--accent-outline);
  outline-offset: 1px;
}
.thumb .tag {
  position: absolute;
  bottom: 4px;
  right: 4px;
  font-size: 9px;
  padding: 1px 5px;
  border-radius: 3px;
  background: var(--thumb-tag-bg);
  color: var(--tag-text);
  pointer-events: none;
}
.thumb .mini-k,
.thumb .mini-x {
  position: absolute;
  top: 4px;
  left: 4px;
  width: 12px;
  height: 12px;
  border-radius: 50%;
  border: 1px solid var(--thumb-dot-border);
}
.thumb .mini-k {
  background: var(--keep-solid);
}
.thumb .mini-x {
  background: var(--reject-solid);
}
footer {
  grid-column: 1 / -1;
  grid-row: 3;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 20px;
  background: var(--bg-header);
  border-top: 1px solid var(--border);
  font-size: 12px;
  color: var(--text-muted);
}
.legend {
  display: flex;
  gap: 16px;
  align-items: center;
}
.legend span {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
kbd {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  height: 20px;
  padding: 0 5px;
  border-radius: 4px;
  background: var(--bg-inset);
  border: 1px solid var(--border-strong);
  border-bottom-width: 2px;
  color: var(--text-key);
  font-family: inherit;
  font-size: 10px;
  font-weight: 650;
}
.stars {
  display: flex;
  gap: 4px;
}
.stars button {
  border: 0;
  background: transparent;
  color: var(--text-faint);
  font-size: 16px;
  cursor: pointer;
  padding: 2px 3px;
  font-family: inherit;
}
.stars button.on,
.stars button:hover {
  color: var(--star);
}
.counts {
  font-variant-numeric: tabular-nums;
}

.meta-bar {
  display: flex;
  align-items: stretch;
  gap: 0;
  margin: 8px 28px 4px;
  padding: 10px 8px;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: 12px;
  font-size: 12px;
  color: var(--text-cool);
  overflow-x: auto;
}
.meta-bar .seg-item {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 0 14px;
  border-right: 1px solid var(--border);
  min-width: 0;
}
.meta-bar .seg-item:last-child {
  border-right: 0;
}
.meta-bar .label {
  font-size: 10px;
  color: var(--text-dim);
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
.meta-bar .value {
  color: var(--text);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  max-width: 260px;
  overflow: hidden;
  text-overflow: ellipsis;
}
.meta-bar .seg-item.lens .value {
  max-width: 320px;
}

.modal-mask {
  position: fixed;
  inset: 0;
  background: var(--overlay);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 50;
}
.modal {
  width: 420px;
  background: var(--bg-modal);
  border: 1px solid var(--border-strong);
  border-radius: 14px;
  padding: 20px 22px;
  color: var(--text);
  box-shadow: 0 24px 60px var(--shadow);
}
.modal h2 {
  font-size: 16px;
  margin-bottom: 8px;
}
.modal .hint {
  font-size: 12px;
  color: var(--text-cool);
  margin-bottom: 16px;
  line-height: 1.5;
}
.modal .hint strong {
  color: var(--text);
}
.modal .field {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 12px;
  font-size: 13px;
}
.modal .field > span {
  width: 72px;
  flex: 0 0 auto;
  color: var(--text-cool);
}
.modal select,
.modal input[type="text"] {
  flex: 1;
  height: 34px;
  border-radius: 8px;
  border: 1px solid var(--border-strong);
  background: var(--bg-inset);
  color: var(--text);
  padding: 0 10px;
  font-family: inherit;
  font-size: 13px;
}
.modal .dest-row {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.modal .dest-row input[type="text"] {
  min-width: 0;
}
.modal .dest-row .btn-ghost {
  flex: 0 0 auto;
  height: 34px;
  white-space: nowrap;
}
.modal .actions {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
  margin-top: 18px;
}
</style>
