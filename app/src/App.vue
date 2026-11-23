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
  filter,
  filteredPhotos,
  folderLabel,
  loadDemoAssets,
  loadError,
  markStatus,
  photoMeta,
  minStars,
  openExportDialog,
  photos,
  pickFolder,
  selectPhoto,
  setFilter,
  setStars,
  showExportDialog,
  step,
  toast,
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

  if (e.key === "ArrowLeft") {
    e.preventDefault();
    step(-1);
    return;
  }
  if (e.key === "ArrowRight") {
    e.preventDefault();
    step(1);
    return;
  }
  if (k === "k") {
    e.preventDefault();
    markStatus("keep");
    return;
  }
  if (k === "x") {
    e.preventDefault();
    markStatus("reject");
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
  void loadDemoAssets();
});
onUnmounted(() => window.removeEventListener("keydown", onKey));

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
        <div class="title">京都行 · 筛选</div>
        <div class="sub">{{ folderLabel }} · {{ counts.total }} 张<span v-if="loadError" class="err"> · {{ loadError }}</span></div>
      </div>
      <div class="right-cluster">
        <button class="btn-ghost" @click="pickFolder">打开文件夹…</button>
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
            v-if="currentPhoto.src"
            ref="imgEl"
            :src="currentPhoto.src"
            :alt="currentPhoto.name"
            draggable="false"
            @load="clampPan"
            :style="{
              transform: `translate(${panX}px, ${panY}px) scale(${viewScale})`,
            }"
          />
          <div v-else class="empty">打开文件夹开始挑选</div>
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
          v-for="p in photos"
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
        <span><kbd>←</kbd><kbd>→</kbd> 翻图</span>
        <span><kbd>K</kbd> 保留</span>
        <span><kbd>X</kbd> 丢弃</span>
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
        {{ currentPhoto.id + 1 }}/{{ counts.total }}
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
          <input
            v-model="exportDest"
            type="text"
            placeholder="留空 = 当前目录下的 selected\"
          />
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
  background: #14161a;
  color: #e7e9ee;
  user-select: none;
}
.app {
  width: 100%;
  height: 100%;
  display: grid;
  grid-template-columns: 300px 1fr;
  grid-template-rows: 56px 1fr 56px;
  background: #14161a;
}
header {
  grid-column: 1 / -1;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 20px;
  background: #191c22;
  border-bottom: 1px solid #262a32;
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
  color: #8d94a1;
  padding-left: 12px;
  border-left: 1px solid #2c313a;
  font-variant-numeric: tabular-nums;
}
.sub .err {
  color: #fda4af;
}
.seg {
  display: flex;
  background: #101216;
  border: 1px solid #2a2f38;
  border-radius: 10px;
  padding: 3px;
  gap: 2px;
}
.seg button {
  border: 0;
  background: transparent;
  color: #9aa1ad;
  font-size: 12px;
  padding: 6px 12px;
  border-radius: 7px;
  font-family: inherit;
  cursor: pointer;
}
.seg button:hover {
  color: #d0d5dd;
}
.seg button.active {
  background: #2b3340;
  color: #f0f2f5;
  font-weight: 600;
}
.btn-ghost {
  height: 34px;
  padding: 0 12px;
  border-radius: 9px;
  background: transparent;
  border: 1px solid #2c313a;
  color: #c5cad3;
  font-size: 13px;
  font-family: inherit;
  cursor: pointer;
}
.btn-ghost:hover {
  border-color: #5b8def;
  color: #e7e9ee;
}
.btn-primary {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  height: 34px;
  padding: 0 14px;
  border-radius: 9px;
  background: #3b6fd4;
  color: white;
  font-size: 13px;
  font-weight: 600;
  border: 0;
  cursor: pointer;
  font-family: inherit;
}
.btn-primary:hover:not(:disabled) {
  background: #4a7fe0;
}
.btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.btn-primary .n {
  background: rgba(255, 255, 255, 0.18);
  border-radius: 5px;
  padding: 1px 6px;
  font-size: 11px;
}
.sheet {
  grid-row: 2;
  grid-column: 1;
  overflow: hidden;
  background: #101216;
  border-right: 1px solid #262a32;
  display: flex;
  flex-direction: column;
}
.sheet-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 14px 8px;
  font-size: 11px;
  color: #7f8794;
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
  background: #2a2f38;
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
  color: #c5cad3;
}
.row:hover {
  background: #1a1f28;
}
.row.selected {
  background: #243147;
  color: #e7e9ee;
  outline: 1px solid #5b8def;
}
.row .dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: 0 0 auto;
  background: #4b5563;
}
.row .dot.keep {
  background: #22c55e;
}
.row .dot.reject {
  background: #f43f5e;
}
.row .name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row .stars-sm {
  color: #f5c542;
  flex: 0 0 auto;
  font-size: 11px;
}
.row .flag {
  width: 14px;
  flex: 0 0 auto;
  text-align: center;
  font-weight: 700;
  font-size: 11px;
  color: #8d94a1;
}
.main {
  grid-row: 2;
  grid-column: 2;
  display: grid;
  grid-template-rows: 1fr auto 110px;
  min-width: 0;
  min-height: 0;
  height: 100%;
  background: #0e1014;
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
  background: #0e1014;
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
  color: #6b7280;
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
  background: rgba(22, 163, 74, 0.15);
  border-color: rgba(34, 197, 94, 0.35);
  color: #86efac;
}
.status-pill.reject {
  background: rgba(225, 29, 72, 0.12);
  border-color: rgba(225, 29, 72, 0.35);
  color: #fda4af;
}
.status-pill .dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
}
.status-pill.keep .dot {
  background: #22c55e;
}
.status-pill.reject .dot {
  background: #f43f5e;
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
  background: rgba(20, 22, 28, 0.92);
  border: 1px solid #2c313a;
  color: #e7e9ee;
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
  border-top: 1px solid #23272f;
  background: #12151a;
}
.strip::-webkit-scrollbar {
  height: 6px;
}
.strip::-webkit-scrollbar-thumb {
  background: #2a2f38;
  border-radius: 999px;
}
.thumb {
  position: relative;
  width: 108px;
  height: 80px;
  border-radius: 5px;
  overflow: hidden;
  flex: 0 0 auto;
  background: #1b1f26;
  cursor: pointer;
}
.thumb img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  display: block;
  pointer-events: none;
  background: #1b1f26;
}
.thumb.current {
  outline: 2px solid #5b8def;
  outline-offset: 1px;
}
.thumb .tag {
  position: absolute;
  bottom: 4px;
  right: 4px;
  font-size: 9px;
  padding: 1px 5px;
  border-radius: 3px;
  background: rgba(0, 0, 0, 0.65);
  color: #d1d5db;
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
  border: 1px solid rgba(0, 0, 0, 0.25);
}
.thumb .mini-k {
  background: #16a34a;
}
.thumb .mini-x {
  background: #e11d48;
}
footer {
  grid-column: 1 / -1;
  grid-row: 3;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 20px;
  background: #191c22;
  border-top: 1px solid #262a32;
  font-size: 12px;
  color: #8d94a1;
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
  background: #101216;
  border: 1px solid #2c313a;
  border-bottom-width: 2px;
  color: #d5dae3;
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
  color: #4b5260;
  font-size: 16px;
  cursor: pointer;
  padding: 2px 3px;
  font-family: inherit;
}
.stars button.on,
.stars button:hover {
  color: #f5c542;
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
  background: #161a21;
  border: 1px solid #262a32;
  border-radius: 12px;
  font-size: 12px;
  color: #9aa1ad;
  overflow-x: auto;
}
.meta-bar .seg-item {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 0 14px;
  border-right: 1px solid #262a32;
  min-width: 0;
}
.meta-bar .seg-item:last-child {
  border-right: 0;
}
.meta-bar .label {
  font-size: 10px;
  color: #6b7280;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
.meta-bar .value {
  color: #e7e9ee;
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
  background: rgba(0, 0, 0, 0.55);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 50;
}
.modal {
  width: 420px;
  background: #1c212a;
  border: 1px solid #2c313a;
  border-radius: 14px;
  padding: 20px 22px;
  color: #e7e9ee;
  box-shadow: 0 24px 60px rgba(0, 0, 0, 0.45);
}
.modal h2 {
  font-size: 16px;
  margin-bottom: 8px;
}
.modal .hint {
  font-size: 12px;
  color: #9aa1ad;
  margin-bottom: 16px;
  line-height: 1.5;
}
.modal .hint strong {
  color: #e7e9ee;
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
  color: #9aa1ad;
}
.modal select,
.modal input[type="text"] {
  flex: 1;
  height: 34px;
  border-radius: 8px;
  border: 1px solid #2c313a;
  background: #101216;
  color: #e7e9ee;
  padding: 0 10px;
  font-family: inherit;
  font-size: 13px;
}
.modal .actions {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
  margin-top: 18px;
}
</style>
