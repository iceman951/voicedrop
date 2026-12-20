<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  Cpu,
  Keyboard,
  Mic,
  Save,
  Square,
} from "lucide-vue-next";
import {
  getConfig,
  getHistory,
  getHudState,
  onConfigUpdated,
  onHistoryUpdated,
  onHudStateChanged,
  saveConfig,
  setActiveModel,
  toggleRecording,
} from "../api";
import type { AppConfig, HistoryEntry, HudPayload } from "../types";
import HistoryTab from "./components/HistoryTab.vue";
import HotkeysTab from "./components/HotkeysTab.vue";
import ModelsTab from "./components/ModelsTab.vue";

type TabKey = "models" | "hotkeys" | "history";

const activeTab = ref<TabKey>("models");
const config = ref<AppConfig | null>(null);
const dirty = ref(false);
const saving = ref(false);
const saveBanner = ref<{ type: "ok" | "warn" | "err"; text: string } | null>(null);

const hud = ref<HudPayload>({
  status: "idle",
  model_id: "",
  model_name: "",
  hotkey_slot: null,
  message: null,
  audio_level: 0,
  elapsed_ms: 0,
});
const history = ref<HistoryEntry[]>([]);

const unlisteners: UnlistenFn[] = [];

onMounted(async () => {
  try {
    const [loadedCfg, loadedHud, loadedHistory] = await Promise.all([
      getConfig(),
      getHudState(),
      getHistory(),
    ]);
    config.value = loadedCfg;
    hud.value = loadedHud;
    history.value = loadedHistory;

    unlisteners.push(
      await onHudStateChanged((payload) => {
        hud.value = payload;
      }),
      await onConfigUpdated((updated) => {
        if (!dirty.value) {
          config.value = updated;
        }
      }),
      await onHistoryUpdated((entries) => {
        history.value = entries;
      }),
    );
  } catch (err) {
    saveBanner.value = { type: "err", text: `Initialization error: ${String(err)}` };
  }
});

onUnmounted(() => {
  for (const fn of unlisteners) {
    fn();
  }
});

const activeModelName = computed(() => {
  if (!config.value) return "—";
  const found = config.value.models.find((m) => m.id === config.value?.active_model_id);
  return found?.name ?? config.value.models[0]?.name ?? "None";
});

function onConfigDraftUpdate(next: AppConfig) {
  config.value = next;
  dirty.value = true;
  saveBanner.value = null;
}

async function onActivateModel(modelId: string) {
  if (!config.value) return;
  if (dirty.value) {
    const next = JSON.parse(JSON.stringify(config.value)) as AppConfig;
    next.active_model_id = modelId;
    config.value = next;
    await onSave();
    return;
  }

  try {
    await setActiveModel(modelId, true);
  } catch (err) {
    saveBanner.value = { type: "err", text: String(err) };
  }
}

async function onSave() {
  if (!config.value) return;
  saving.value = true;
  saveBanner.value = null;

  try {
    const res = await saveConfig(config.value);
    config.value = res.config;
    dirty.value = false;
    if (res.warnings.length > 0) {
      saveBanner.value = {
        type: "warn",
        text: `Saved with hotkey warnings: ${res.warnings.join(" | ")}`,
      };
    } else {
      saveBanner.value = { type: "ok", text: "Settings saved & global hotkeys synced." };
    }
  } catch (err) {
    saveBanner.value = { type: "err", text: `Failed to save: ${String(err)}` };
  } finally {
    saving.value = false;
  }
}

async function onToggleDictation() {
  await toggleRecording();
}
</script>

<template>
  <div class="flex h-screen flex-col bg-slate-950 text-slate-100">
    <!-- Top Header -->
    <header class="flex items-center justify-between border-b border-slate-800/90 bg-slate-950/90 px-5 py-3.5">
      <div class="flex items-center gap-3">
        <div class="flex h-9 w-9 items-center justify-center rounded-xl bg-gradient-to-br from-cyan-400 to-emerald-500 text-slate-950 shadow-lg shadow-cyan-500/20">
          <Mic class="h-5 w-5" />
        </div>
        <div>
          <h1 class="text-sm font-bold tracking-tight text-slate-100">VoiceDrop</h1>
          <p class="text-[11px] text-slate-400">
            Active:
            <span class="font-medium text-cyan-300">{{ activeModelName }}</span>
            <span class="mx-1.5 text-slate-600">•</span>
            <span class="capitalize">{{ hud.status }}</span>
          </p>
        </div>
      </div>

      <div class="flex items-center gap-2.5">
        <button
          type="button"
          :disabled="hud.status === 'transcribing'"
          @click="onToggleDictation"
          class="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-semibold transition disabled:opacity-50"
          :class="
            hud.status === 'recording'
              ? 'border-rose-500/70 bg-rose-500/20 text-rose-200 hover:bg-rose-500/30'
              : 'border-slate-700 bg-slate-900 text-slate-200 hover:border-cyan-500/60 hover:text-cyan-200'
          "
        >
          <Square v-if="hud.status === 'recording'" class="h-3.5 w-3.5 fill-current" />
          <Mic v-else class="h-3.5 w-3.5 text-cyan-400" />
          {{ hud.status === "recording" ? "Stop & Paste" : "Test Dictate" }}
        </button>

        <button
          type="button"
          :disabled="!dirty || saving"
          @click="onSave"
          class="inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition"
          :class="
            dirty
              ? 'bg-cyan-500 text-slate-950 shadow-sm shadow-cyan-500/30 hover:bg-cyan-400'
              : 'cursor-not-allowed bg-slate-800 text-slate-500'
          "
        >
          <Save class="h-3.5 w-3.5" />
          {{ saving ? "Saving..." : "Save Changes" }}
        </button>
      </div>
    </header>

    <!-- Navigation Tabs -->
    <nav class="flex items-center justify-between border-b border-slate-800/80 bg-slate-900/40 px-5">
      <div class="flex gap-1">
        <button
          type="button"
          @click="activeTab = 'models'"
          class="inline-flex items-center gap-1.5 border-b-2 px-3.5 py-2.5 text-xs font-semibold transition"
          :class="
            activeTab === 'models'
              ? 'border-cyan-400 text-cyan-300'
              : 'border-transparent text-slate-400 hover:text-slate-200'
          "
        >
          <Cpu class="h-3.5 w-3.5" />
          Models
        </button>

        <button
          type="button"
          @click="activeTab = 'hotkeys'"
          class="inline-flex items-center gap-1.5 border-b-2 px-3.5 py-2.5 text-xs font-semibold transition"
          :class="
            activeTab === 'hotkeys'
              ? 'border-cyan-400 text-cyan-300'
              : 'border-transparent text-slate-400 hover:text-slate-200'
          "
        >
          <Keyboard class="h-3.5 w-3.5" />
          Hotkeys & Audio
        </button>

        <button
          type="button"
          @click="activeTab = 'history'"
          class="inline-flex items-center gap-1.5 border-b-2 px-3.5 py-2.5 text-xs font-semibold transition"
          :class="
            activeTab === 'history'
              ? 'border-cyan-400 text-cyan-300'
              : 'border-transparent text-slate-400 hover:text-slate-200'
          "
        >
          <Clock class="h-3.5 w-3.5" />
          History
          <span
            v-if="history.length > 0"
            class="rounded-full bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-300"
          >
            {{ history.length }}
          </span>
        </button>
      </div>

      <span class="text-[11px] text-slate-500">
        Closing this window minimizes VoiceDrop to the System Tray
      </span>
    </nav>

    <!-- Status Banner -->
    <div
      v-if="saveBanner"
      class="flex items-center gap-2 border-b px-5 py-2 text-xs"
      :class="{
        'border-emerald-500/30 bg-emerald-500/10 text-emerald-200': saveBanner.type === 'ok',
        'border-amber-500/30 bg-amber-500/10 text-amber-200': saveBanner.type === 'warn',
        'border-rose-500/30 bg-rose-500/10 text-rose-200': saveBanner.type === 'err',
      }"
    >
      <CheckCircle2 v-if="saveBanner.type === 'ok'" class="h-4 w-4 shrink-0" />
      <AlertTriangle v-else class="h-4 w-4 shrink-0" />
      <span class="truncate">{{ saveBanner.text }}</span>
    </div>

    <!-- Main Content -->
    <main class="flex-1 overflow-y-auto p-5">
      <template v-if="config">
        <ModelsTab
          v-if="activeTab === 'models'"
          :config="config"
          @update:config="onConfigDraftUpdate"
          @activate-model="onActivateModel"
        />
        <HotkeysTab
          v-else-if="activeTab === 'hotkeys'"
          :config="config"
          @update:config="onConfigDraftUpdate"
        />
        <HistoryTab v-else :history="history" />
      </template>

      <div v-else class="flex h-full items-center justify-center text-xs text-slate-400">
        Loading VoiceDrop configuration...
      </div>
    </main>
  </div>
</template>
