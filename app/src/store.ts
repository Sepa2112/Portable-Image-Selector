import { computed, reactive, ref } from "vue";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { FilterKey, Photo, PhotoStatus, Snapshot } from "./types";

export interface ImageEntry {
  name: string;
  path: string;
  size: number;
}

interface FileState {
  status: string;
  stars: number;
}

interface SelectionState {
  files: Record<string, FileState>;
}

export interface PhotoMeta {
  iso: string;
  shutter: string;
  aperture: string;
  exposure: string;
  focal: string;
  lens: string;
  size: string;
}

const emptyMeta: PhotoMeta = {
  iso: "—",
  shutter: "—",
  aperture: "—",
  exposure: "—",
  focal: "—",
  lens: "—",
  size: "—",
};

export const photoMeta = ref<PhotoMeta>({ ...emptyMeta });

const photos = reactive<Photo[]>([]);
const undoStack = reactive<Snapshot[]>([]);

export const filter = ref<FilterKey>("all");
export const currentId = ref(0);
export const toast = ref("");
export const folderLabel = ref("尚未打开文件夹");
export const currentDir = ref("");
export const loaded = ref(false);
export const loadError = ref("");

/** Export dialog state */
export const showExportDialog = ref(false);
export const exportMode = ref<"copy" | "move">("copy");
export const exportDest = ref("");
export const minStars = ref(0);

/** Theme state */
export const theme = ref<"dark" | "light">(
  (localStorage.getItem("theme") as "dark" | "light") || "light",
);

export function toggleTheme() {
  theme.value = theme.value === "dark" ? "light" : "dark";
  localStorage.setItem("theme", theme.value);
}

let toastTimer: number | undefined;
let nextId = 1;

const emptyPhoto: Photo = {
  id: 0,
  src: "",
  name: "",
  meta: "",
  status: "pending",
  stars: 0,
};

export const filteredPhotos = computed(() => {
  if (filter.value === "all") return photos;
  return photos.filter((p) => p.status === filter.value);
});

/** Invariant: currentId is either 0 (no selection) or an id inside filteredPhotos. */
export const currentPhoto = computed<Photo>(
  () => filteredPhotos.value.find((p) => p.id === currentId.value) ?? emptyPhoto,
);

export const counts = computed(() => {
  const keep = photos.filter((p) => p.status === "keep").length;
  const reject = photos.filter((p) => p.status === "reject").length;
  return {
    total: photos.length,
    keep,
    reject,
    pending: photos.length - keep - reject,
  };
});

export const exportableCount = computed(
  () =>
    photos.filter(
      (p) => p.status === "keep" && p.stars >= minStars.value,
    ).length,
);

export function showToast(msg: string) {
  toast.value = msg;
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.value = "";
  }, 2200);
}

function setCurrent(id: number) {
  currentId.value = id;
  void refreshMeta();
}

export function selectPhoto(id: number) {
  setCurrent(id);
}

function clearSelection() {
  setCurrent(0);
}

/**
 * After a photo leaves the current tab, select the next item inside the tab
 * (by id order, wrapping to the first). Clears the selection when the tab is empty.
 */
function syncSelection(anchorId: number) {
  const list = filteredPhotos.value;
  if (!list.length) {
    clearSelection();
    return;
  }
  if (list.some((p) => p.id === currentId.value)) return;
  setCurrent((list.find((p) => p.id > anchorId) ?? list[0]).id);
}

let metaSeq = 0;

async function refreshMeta() {
  const seq = ++metaSeq;
  const p = filteredPhotos.value.find((x) => x.id === currentId.value);
  if (!p || !currentDir.value) {
    photoMeta.value = { ...emptyMeta };
    return;
  }
  try {
    const meta = await invoke<PhotoMeta>("read_photo_meta", {
      dir: currentDir.value,
      fileName: p.name,
    });
    if (seq === metaSeq) photoMeta.value = meta;
  } catch {
    if (seq === metaSeq) photoMeta.value = { ...emptyMeta };
  }
}

function pushUndo(id: number, status: PhotoStatus, stars: number) {
  undoStack.push({ id, status, stars });
  if (undoStack.length > 50) undoStack.shift();
}

function buildSelection(): SelectionState {
  const files: Record<string, FileState> = {};
  for (const p of photos) {
    if (p.status !== "pending" || p.stars > 0) {
      files[p.name] = { status: p.status, stars: p.stars };
    }
  }
  return { files };
}

async function persistSelection() {
  if (!currentDir.value) return;
  try {
    await invoke("save_selection", {
      dir: currentDir.value,
      state: buildSelection(),
    });
  } catch (err) {
    showToast(`保存 selection.json 失败：${err}`);
  }
}

export async function loadDir(dir: string) {
  loadError.value = "";
  try {
    await invoke<string>("allow_read_dir", { dir });
    const entries = await invoke<ImageEntry[]>("list_images", { dir });
    const selection = await invoke<SelectionState>("load_selection", { dir });
    const isNewDir = dir !== currentDir.value;
    currentDir.value = dir;
    if (isNewDir) filter.value = "all";
    folderLabel.value = dir;
    photos.splice(0, photos.length);
    undoStack.splice(0, undoStack.length);
    nextId = 1;
    for (const e of entries) {
      const st = selection.files?.[e.name];
      photos.push({
        id: nextId++,
        src: convertFileSrc(e.path),
        name: e.name,
        meta: `${(e.size / 1024).toFixed(0)} KB`,
        status: (st?.status as PhotoStatus) || "pending",
        stars: st?.stars ?? 0,
      });
    }
    const list = filteredPhotos.value;
    setCurrent(list[0]?.id ?? 0);
    loaded.value = true;
    showToast(
      photos.length
        ? `已加载 ${photos.length} 张`
        : "这个文件夹里没有图片",
    );
  } catch (err) {
    loadError.value = String(err);
    loaded.value = false;
    showToast(`加载失败：${err}`);
  }
}

export async function pickFolder() {
  try {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "选择图片文件夹",
    });
    if (!selected) return;
    const dir = Array.isArray(selected) ? selected[0] : selected;
    await loadDir(dir);
  } catch (err) {
    showToast(`无法打开文件夹：${err}`);
  }
}

/** Move file to `_rejected`, or restore on undo. */
export async function markStatus(status: PhotoStatus) {
  const p = photos.find((x) => x.id === currentId.value);
  if (!p || !currentDir.value || p.status === status) return;

  if (status === "reject") {
    try {
      const dest = await invoke<string>("reject_file", {
        dir: currentDir.value,
        fileName: p.name,
      });
      p.src = convertFileSrc(dest);
    } catch (err) {
      showToast(`丢弃失败：${err}`);
      return;
    }
  } else if (p.status === "reject") {
    try {
      const dest = await invoke<string>("restore_file", {
        dir: currentDir.value,
        fileName: p.name,
      });
      p.src = convertFileSrc(dest);
    } catch (err) {
      showToast(`恢复失败：${err}`);
      return;
    }
  }

  pushUndo(p.id, p.status, p.stars);
  p.status = status;
  advanceAfterMark(p.id);
  await persistSelection();
  showToast(
    status === "reject" ? `已移入 _rejected · ${p.name}` : `已保留 ${p.name}`,
  );
}

/**
 * Pick the next photo after a mark, in the same synchronous block as the
 * status change so Vue never renders a frame with a stale selection.
 */
function advanceAfterMark(markedId: number) {
  const list = filteredPhotos.value;
  if (!list.length) {
    clearSelection();
    return;
  }
  if (list.some((x) => x.id === markedId)) {
    // Still visible (filter === "all"): triage semantics — jump to the next
    // pending photo (wrapping to the first one); stay put when none remain.
    const idx = list.findIndex((x) => x.id === markedId);
    const next =
      list.slice(idx + 1).find((x) => x.status === "pending") ??
      list.find((x) => x.status === "pending");
    if (next) setCurrent(next.id);
    return;
  }
  syncSelection(markedId);
}

export async function setStars(n: number) {
  const p = photos.find((x) => x.id === currentId.value);
  if (!p) return;
  pushUndo(p.id, p.status, p.stars);
  p.stars = n;
  await persistSelection();
  showToast(n ? `★${n}` : "清除星级");
}

export async function undo() {
  const last = undoStack[undoStack.length - 1];
  if (!last) {
    showToast("没有可撤销的操作");
    return;
  }
  const p = photos.find((x) => x.id === last.id);
  if (!p) {
    undoStack.pop();
    return;
  }

  // Keep the file system in sync with the restored status.
  if (currentDir.value && p.status === "reject" && last.status !== "reject") {
    try {
      const dest = await invoke<string>("restore_file", {
        dir: currentDir.value,
        fileName: p.name,
      });
      p.src = convertFileSrc(dest);
    } catch (err) {
      showToast(`恢复失败：${err}`);
      return;
    }
  } else if (
    currentDir.value &&
    p.status !== "reject" &&
    last.status === "reject"
  ) {
    try {
      const dest = await invoke<string>("reject_file", {
        dir: currentDir.value,
        fileName: p.name,
      });
      p.src = convertFileSrc(dest);
    } catch (err) {
      showToast(`丢弃失败：${err}`);
      return;
    }
  }

  undoStack.pop();
  p.status = last.status;
  p.stars = last.stars;
  await persistSelection();
  showToast("已撤销");
  if (filteredPhotos.value.some((x) => x.id === last.id)) {
    setCurrent(last.id);
  } else {
    syncSelection(last.id);
  }
}

export function step(delta: number) {
  const list = filteredPhotos.value;
  if (!list.length) return;
  const pos = list.findIndex((p) => p.id === currentId.value);
  const nextPos = pos < 0 ? 0 : (pos + delta + list.length) % list.length;
  selectPhoto(list[nextPos].id);
}

export function openExportDialog() {
  const keepers = photos.filter((p) => p.status === "keep");
  if (!keepers.length) {
    showToast("还没有保留的图片");
    return;
  }
  if (!currentDir.value) {
    showToast("请先打开文件夹");
    return;
  }
  exportMode.value = "copy";
  minStars.value = 0;
  exportDest.value = "";
  showExportDialog.value = true;
}

export function closeExportDialog() {
  showExportDialog.value = false;
}

export async function confirmExport() {
  const keepers = photos.filter(
    (p) => p.status === "keep" && p.stars >= minStars.value,
  );
  if (!keepers.length) {
    showToast("没有符合星级条件的保留图片");
    return;
  }
  if (!currentDir.value) {
    showToast("请先打开文件夹");
    return;
  }
  try {
    const msg = await invoke<string>("export_keepers", {
      srcDir: currentDir.value,
      destDir: exportDest.value.trim() || null,
      fileNames: keepers.map((p) => p.name),
      mode: exportMode.value,
    });
    showExportDialog.value = false;
    showToast(msg);
    if (exportMode.value === "move") {
      await loadDir(currentDir.value);
    }
  } catch (err) {
    showToast(`导出失败：${err}`);
  }
}

export function setFilter(key: FilterKey) {
  filter.value = key;
  const list = filteredPhotos.value;
  if (!list.length) {
    clearSelection();
    return;
  }
  if (!list.some((p) => p.id === currentId.value)) setCurrent(list[0].id);
}

export { photos };
