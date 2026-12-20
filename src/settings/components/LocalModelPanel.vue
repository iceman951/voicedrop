<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { Check, Download, Trash2, X } from "lucide-vue-next";
import {
  cancelLocalModelDownload,
  deleteLocalModel,
  downloadLocalModel,
  onLocalModelProgress,
} from "../../api";
import type { LocalModelStatus } from "../../types";

const props = defineProps<{
  model: LocalModelStatus;
}>();

/** Downloaded bytes by model id, so switching profiles does not mix up two downloads. */
const progress = ref<Record<string, number>>({});
const error = ref<string | null>(null);

const downloading = computed(() => props.model.downloading || props.model.id in progress.value);
const percent = computed(() =>
  Math.floor((100 * (progress.value[props.model.id] ?? 0)) / props.model.total_bytes),
);

watch(
  () => props.model.id,
  () => (error.value = null),
);

let unlisten: UnlistenFn | undefined;
let unmounted = false;
onMounted(async () => {
  const stop = await onLocalModelProgress((p) => {
    progress.value[p.id] = p.downloaded_bytes;
  });
  if (unmounted) stop();
  else unlisten = stop;
});
onUnmounted(() => {
  unmounted = true;
  unlisten?.();
});

// The backend list is refreshed when a download ends, also one that was started before this panel opened.
watch(
  () => props.model,
  (model) => {
    if (!model.downloading) delete progress.value[model.id];
  },
);

async function download() {
  const id = props.model.id;
  error.value = null;
  progress.value[id] = 0;
  try {
    await downloadLocalModel(id);
  } catch (err) {
    if (props.model.id === id) error.value = String(err);
  } finally {
    delete progress.value[id];
  }
}

async function remove() {
  error.value = null;
  try {
    await deleteLocalModel(props.model.id);
  } catch (err) {
    error.value = String(err);
  }
}

function megabytes(bytes: number): string {
  return `${Math.round(bytes / 1_000_000)} MB`;
}
</script>

<template>
  <div class="flex flex-col gap-2.5 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
    <p class="text-xs text-slate-300">{{ model.description }}</p>
    <p class="text-[11px] text-slate-400">
      Runs on this computer. No API key, and your voice is never uploaded.
    </p>

    <div v-if="downloading" class="flex items-center gap-3">
      <div
        class="h-1.5 flex-1 overflow-hidden rounded-full bg-slate-800"
        role="progressbar"
        :aria-valuenow="percent"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-label="`Downloading ${model.name}`"
      >
        <div class="h-full bg-cyan-400 transition-all" :style="{ width: `${percent}%` }" />
      </div>
      <span class="w-9 text-right font-mono text-[11px] text-slate-300">{{ percent }}%</span>
      <button
        type="button"
        @click="cancelLocalModelDownload(model.id)"
        class="inline-flex items-center gap-1 rounded-lg border border-slate-700 px-2.5 py-1 text-xs text-slate-300 transition hover:border-slate-500 hover:text-slate-100"
      >
        <X class="h-3.5 w-3.5" />
        Cancel
      </button>
    </div>

    <div v-else-if="model.installed" class="flex items-center justify-between">
      <span class="inline-flex items-center gap-1.5 text-xs font-medium text-emerald-300">
        <Check class="h-3.5 w-3.5" />
        Downloaded ({{ megabytes(model.total_bytes) }})
      </span>
      <button
        type="button"
        @click="remove"
        class="inline-flex items-center gap-1 rounded-lg border border-slate-700 px-2.5 py-1 text-xs text-slate-300 transition hover:border-rose-500/50 hover:text-rose-300"
      >
        <Trash2 class="h-3.5 w-3.5" />
        Remove download
      </button>
    </div>

    <button
      v-else
      type="button"
      @click="download"
      class="inline-flex items-center gap-1.5 self-start rounded-lg bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 transition hover:bg-cyan-400"
    >
      <Download class="h-3.5 w-3.5" />
      Download ({{ megabytes(model.total_bytes) }})
    </button>

    <p v-if="error" class="text-xs text-orange-300">{{ error }}</p>

    <p class="border-t border-slate-800 pt-2 text-[11px] leading-relaxed text-slate-500">
      {{ model.credit }}. License: {{ model.license }}.<br />
      <span class="select-all break-all font-mono text-[10px]">{{ model.homepage }}</span>
    </p>
  </div>
</template>
