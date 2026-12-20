<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getHudState, onHudStateChanged } from "../api";
import type { HudPayload } from "../types";

const hud = ref<HudPayload>({
  status: "idle",
  model_id: "",
  model_name: "VoiceDrop",
  hotkey_slot: null,
  message: null,
  audio_level: 0,
  elapsed_ms: 0,
});

let unlisten: UnlistenFn | null = null;

onMounted(async () => {
  try {
    hud.value = await getHudState();
  } catch {
    // Ignore when previewed outside Tauri shell
  }
  unlisten = await onHudStateChanged((payload) => {
    hud.value = payload;
  });
});

onUnmounted(() => {
  if (unlisten) {
    unlisten();
  }
});

const statusLabel = computed(() => {
  if (hud.value.status === "recording") {
    const secs = Math.floor(hud.value.elapsed_ms / 1000);
    const mins = Math.floor(secs / 60);
    const rem = secs % 60;
    return `${String(mins).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  }
  if (hud.value.status === "transcribing") {
    return "Transcribing";
  }
  if (hud.value.status === "error") {
    return hud.value.message || "Error";
  }
  return hud.value.message || "Idle";
});

const borderClass = computed(() => {
  switch (hud.value.status) {
    case "recording":
      return "border-rose-500/60 shadow-[0_8px_28px_rgba(244,63,94,0.28)]";
    case "transcribing":
      return "border-amber-400/60 shadow-[0_8px_28px_rgba(245,158,11,0.24)]";
    case "error":
      return "border-orange-500/70 shadow-[0_8px_28px_rgba(249,115,22,0.28)]";
    default:
      return "border-cyan-400/40 shadow-[0_8px_24px_rgba(0,0,0,0.45)]";
  }
});

const waveBarHeights = computed(() => {
  const lvl = Math.min(1, Math.max(0.08, hud.value.audio_level));
  const weights = [0.55, 0.9, 1.0, 0.82, 0.48];
  return weights.map((w) => Math.max(4, Math.round(4 + lvl * w * 14)));
});
</script>

<template>
  <div class="flex h-full w-full items-center justify-center p-1.5">
    <div
      class="flex h-11 max-w-[304px] items-center gap-2.5 rounded-full border bg-slate-950/92 px-3.5 text-slate-100 backdrop-blur-md transition-colors duration-150"
      :class="borderClass"
    >
      <!-- Status glyph -->
      <div class="flex shrink-0 items-center justify-center">
        <span
          v-if="hud.status === 'recording'"
          class="relative flex h-2.5 w-2.5"
        >
          <span
            class="absolute inline-flex h-full w-full animate-ping rounded-full bg-rose-400 opacity-75"
          />
          <span class="relative inline-flex h-2.5 w-2.5 rounded-full bg-rose-500" />
        </span>

        <span
          v-else-if="hud.status === 'transcribing'"
          class="h-3.5 w-3.5 animate-spin rounded-full border-2 border-amber-400/30 border-t-amber-400"
        />

        <span
          v-else-if="hud.status === 'error'"
          class="inline-flex h-2.5 w-2.5 rounded-full bg-orange-500"
        />

        <span
          v-else
          class="inline-flex h-2.5 w-2.5 rounded-full bg-cyan-400"
        />
      </div>

      <!-- Model info + status -->
      <div class="flex min-w-0 flex-1 flex-col leading-tight">
        <div class="flex items-center gap-1.5">
          <span
            v-if="hud.hotkey_slot !== null"
            class="shrink-0 rounded bg-slate-800 px-1 py-0.5 font-mono text-[10px] font-semibold text-cyan-300"
          >
            #{{ hud.hotkey_slot }}
          </span>
          <span class="truncate text-xs font-semibold tracking-tight text-slate-100">
            {{ hud.model_name }}
          </span>
        </div>
        <span
          class="truncate text-[10px]"
          :class="{
            'font-mono text-rose-300': hud.status === 'recording',
            'text-amber-300': hud.status === 'transcribing',
            'text-orange-300': hud.status === 'error',
            'text-slate-400': hud.status === 'idle',
          }"
        >
          {{ statusLabel }}
        </span>
      </div>

      <!-- Live audio waveform when recording -->
      <div
        v-if="hud.status === 'recording'"
        class="flex h-5 shrink-0 items-center gap-[2px] pl-1"
      >
        <span
          v-for="(h, idx) in waveBarHeights"
          :key="idx"
          class="w-[3px] rounded-full bg-rose-400 transition-[height] duration-75"
          :style="{ height: `${h}px` }"
        />
      </div>
    </div>
  </div>
</template>
