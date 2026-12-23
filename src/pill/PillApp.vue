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
  live_text: "",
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
    return `${mins}:${String(rem).padStart(2, "0")}`;
  }
  if (hud.value.status === "transcribing") {
    return "Transcribing";
  }
  return hud.value.message;
});

const waveBarHeights = computed(() => {
  const lvl = Math.min(1, Math.max(0.08, hud.value.audio_level));
  const weights = [0.55, 0.9, 1.0, 0.82, 0.48];
  return weights.map((w) => Math.max(4, Math.round(4 + lvl * w * 14)));
});
</script>

<template>
  <div class="flex h-full w-full items-start justify-center px-2 py-3">
    <div
      class="border border-line-strong bg-canvas px-4 text-[13px] text-ink shadow-md shadow-black/20"
      :class="hud.live_text ? 'w-full rounded-2xl pb-2.5' : 'max-w-80 rounded-full'"
    >
      <div class="flex h-9.5 items-center gap-2.5">
        <span v-if="hud.status === 'recording'" class="relative flex h-2 w-2 shrink-0">
          <span
            class="absolute inline-flex h-full w-full rounded-full bg-accent opacity-60 motion-safe:animate-ping"
          />
          <span class="relative inline-flex h-2 w-2 rounded-full bg-accent" />
        </span>
        <span
          v-else-if="hud.status === 'transcribing'"
          class="h-3.5 w-3.5 shrink-0 animate-spin rounded-full border-2 border-line-strong border-t-accent"
        />
        <span
          v-else
          class="h-2 w-2 shrink-0 rounded-full"
          :class="hud.status === 'error' ? 'bg-danger' : 'bg-accent'"
        />

        <!-- An error needs the room more than the model name does -->
        <span v-if="hud.status === 'error'" class="line-clamp-2 min-w-0 text-[11px] leading-tight">
          {{ hud.message || "Something went wrong" }}
        </span>
        <template v-else>
          <span class="min-w-0 truncate font-medium" :class="{ 'mr-auto': hud.live_text }">
            {{ hud.model_name }}
          </span>
          <span v-if="statusLabel" class="shrink-0 text-xs tabular-nums text-muted">
            {{ statusLabel }}
          </span>
        </template>

        <span v-if="hud.status === 'recording'" class="flex h-5 shrink-0 items-center gap-[2px]">
          <span
            v-for="(h, idx) in waveBarHeights"
            :key="idx"
            class="w-[3px] rounded-full bg-ink transition-[height] duration-75"
            :style="{ height: `${h}px` }"
          />
        </span>
      </div>

      <!-- Two lines; older text moves out at the top -->
      <div
        v-if="hud.live_text"
        class="flex max-h-13 flex-col justify-end overflow-hidden text-[15px] leading-6.5"
      >
        <p class="wrap-anywhere">{{ hud.live_text }}</p>
      </div>
    </div>
  </div>
</template>
