<script setup lang="ts">
import { ref } from "vue";
import { Check, Copy } from "lucide-vue-next";
import { clearHistory, copyToClipboard } from "../../api";
import type { HistoryEntry } from "../../types";
import KeyCaps from "./ui/KeyCaps.vue";

defineProps<{
  history: HistoryEntry[];
  dictationShortcut: string;
}>();

const copiedId = ref<string | null>(null);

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
  });
}
</script>

<template>
  <div class="mx-auto flex min-h-full max-w-2xl flex-col px-6 py-6">
    <header class="flex items-start justify-between gap-4">
      <div>
        <h2 class="text-lg font-semibold tracking-tight">History</h2>
        <p class="mt-0.5 text-[13px] text-faint">
          Your last 30 dictations. Cleared when you quit VoiceDrop.
        </p>
      </div>
      <button v-if="history.length > 0" type="button" class="btn btn-quiet" @click="onClear">
        Clear all
      </button>
    </header>

    <div
      v-if="history.length === 0"
      class="flex flex-1 flex-col items-center justify-center pb-16 text-center"
    >
      <p class="text-[15px] font-medium">Nothing dictated yet</p>
      <p class="mt-1.5 max-w-xs text-[13px] leading-relaxed text-muted">
        Click into any text field, start dictating, and the text is pasted at your cursor.
      </p>
      <KeyCaps v-if="dictationShortcut" class="mt-4" :shortcut="dictationShortcut" />
    </div>

    <ul v-else class="mt-4 divide-y divide-line">
      <li v-for="item in history" :key="item.id" class="flex items-start gap-4 py-4">
        <div class="min-w-0 flex-1">
          <p class="whitespace-pre-wrap break-words text-sm leading-relaxed">{{ item.text }}</p>
          <p class="mt-1.5 flex gap-3 text-xs tabular-nums text-faint">
            <span class="shrink-0">{{ formatTime(item.timestamp) }}</span>
            <span class="truncate">{{ item.model_name }}</span>
            <span class="shrink-0">
              {{ (item.duration_ms / 1000).toFixed(1) }} s audio, {{ item.latency_ms }} ms to transcribe
            </span>
          </p>
        </div>

        <button type="button" class="btn btn-quiet -my-1 px-2.5!" @click="copyEntry(item)">
          <Check v-if="copiedId === item.id" class="h-4 w-4 text-ok" />
          <Copy v-else class="h-4 w-4" />
          {{ copiedId === item.id ? "Copied" : "Copy" }}
        </button>
      </li>
    </ul>
  </div>
</template>
