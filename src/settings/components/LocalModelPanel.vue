<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { Check, Download } from "lucide-vue-next";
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
  <div class="rounded-xl bg-surface p-4">
    <p class="text-[13px] leading-relaxed">{{ model.description }}</p>
    <p class="mt-1 text-xs leading-relaxed text-muted">
      Runs on this computer. No API key, and your voice is never uploaded.
    </p>

    <div class="mt-3 flex min-h-9 items-center gap-3">
      <template v-if="downloading">
        <div
          class="h-1.5 flex-1 overflow-hidden rounded-full bg-raised"
          role="progressbar"
          :aria-valuenow="percent"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-label="`Downloading ${model.name}`"
        >
          <div class="h-full bg-accent transition-all" :style="{ width: `${percent}%` }" />
        </div>
        <span class="w-9 text-right text-xs tabular-nums text-muted">{{ percent }}%</span>
        <button type="button" class="btn btn-quiet" @click="cancelLocalModelDownload(model.id)">
          Cancel
        </button>
      </template>

      <template v-else-if="model.installed">
        <span class="flex flex-1 items-center gap-1.5 text-[13px] text-ok">
          <Check class="h-4 w-4" />
          Downloaded, {{ megabytes(model.total_bytes) }}
        </span>
        <button type="button" class="btn btn-quiet hover:text-danger!" @click="remove">
          Remove download
        </button>
      </template>

      <button v-else type="button" class="btn btn-primary" @click="download">
        <Download class="h-4 w-4" />
        Download {{ megabytes(model.total_bytes) }}
      </button>
    </div>

    <p v-if="error" class="mt-2 break-words text-[13px] text-danger" role="alert">{{ error }}</p>

    <p class="mt-3 text-[11px] leading-relaxed text-faint">
      {{ model.credit }}. License: {{ model.license }}.
      <span class="select-all break-all">{{ model.homepage }}</span>
    </p>
  </div>
</template>
