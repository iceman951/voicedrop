<script setup lang="ts">
import { onMounted, ref } from "vue";
import { Check, Copy, FileJson, Trash2 } from "lucide-vue-next";
import { clearHistory, copyToClipboard, getConfigPath } from "../../api";
import type { HistoryEntry } from "../../types";

defineProps<{
  history: HistoryEntry[];
}>();

const copiedId = ref<string | null>(null);
const configPath = ref<string>("");

onMounted(async () => {
  try {
    configPath.value = await getConfigPath();
  } catch {
    configPath.value = "(unavailable outside desktop runtime)";
  }
});

async function copyEntry(entry: HistoryEntry) {
  try {
    await copyToClipboard(entry.text);
    copiedId.value = entry.id;
    setTimeout(() => {
      if (copiedId.value === entry.id) {
        copiedId.value = null;
      }
    }, 1500);
  } catch {
    // Ignore error
  }
}

async function onClear() {
  await clearHistory();
}

function formatTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}
</script>

<template>
  <div class="flex h-full flex-col gap-4">
    <div class="flex items-center justify-between">
      <div>
        <h2 class="text-sm font-semibold text-slate-100">Session Dictation History</h2>
        <p class="text-xs text-slate-400">
          Kept in memory only (last 30 items, cleared on exit).
        </p>
      </div>

      <button
        type="button"
        :disabled="history.length === 0"
        @click="onClear"
        class="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-300 transition hover:border-rose-500/50 hover:text-rose-200 disabled:cursor-not-allowed disabled:opacity-40"
      >
        <Trash2 class="h-3.5 w-3.5" />
        Clear
      </button>
    </div>

    <div
      v-if="history.length === 0"
      class="flex flex-1 flex-col items-center justify-center rounded-2xl border border-dashed border-slate-800 bg-slate-900/30 p-8 text-center"
    >
      <p class="text-sm font-medium text-slate-300">No transcriptions yet</p>
      <p class="mt-1 max-w-md text-xs text-slate-500">
        Focus any text field in another app, press your dictation hotkey, speak Thai, English, or mixed text, and it will be pasted directly at your cursor.
      </p>
    </div>

    <div v-else class="flex max-h-[380px] flex-col gap-2.5 overflow-y-auto pr-1">
      <div
        v-for="item in history"
        :key="item.id"
        class="rounded-xl border border-slate-800/80 bg-slate-900/50 p-3.5"
      >
        <div class="mb-2 flex items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2 text-[11px] text-slate-400">
            <span class="font-mono text-slate-300">{{ formatTime(item.timestamp) }}</span>
            <span class="rounded bg-slate-800 px-1.5 py-0.5 font-medium text-cyan-300">
              {{ item.model_name }}
            </span>
            <span>{{ (item.duration_ms / 1000).toFixed(1) }}s audio</span>
            <span>{{ item.latency_ms }}ms STT</span>
          </div>

          <button
            type="button"
            @click="copyEntry(item)"
            class="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-950 px-2 py-1 text-[11px] text-slate-200 transition hover:border-cyan-500/60"
          >
            <Check v-if="copiedId === item.id" class="h-3 w-3 text-emerald-400" />
            <Copy v-else class="h-3 w-3" />
            {{ copiedId === item.id ? "Copied" : "Copy" }}
          </button>
        </div>

        <p class="whitespace-pre-wrap break-words text-sm leading-relaxed text-slate-100">
          {{ item.text }}
        </p>
      </div>
    </div>

    <!-- Config file path footer -->
    <div class="mt-auto flex items-center gap-2 rounded-xl border border-slate-800/80 bg-slate-900/40 px-3 py-2 text-xs text-slate-400">
      <FileJson class="h-4 w-4 shrink-0 text-cyan-400" />
      <span class="shrink-0 font-medium text-slate-300">Config file:</span>
      <code class="truncate font-mono text-[11px] text-slate-400" :title="configPath">
        {{ configPath }}
      </code>
    </div>
  </div>
</template>
