<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { AudioLines, Check, Clock, Keyboard, Mic, Square, X } from "lucide-vue-next";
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
import logo from "../../app-icon.svg";
import HistoryTab from "./components/HistoryTab.vue";
import HotkeysTab from "./components/HotkeysTab.vue";
import ModelsTab from "./components/ModelsTab.vue";
import KeyCaps from "./components/ui/KeyCaps.vue";

type TabKey = "models" | "hotkeys" | "history";

const tabs = [
  { key: "models", label: "Models", icon: AudioLines },
  { key: "hotkeys", label: "Hotkeys & Audio", icon: Keyboard },
  { key: "history", label: "History", icon: Clock },
] as const;

const activeTab = ref<TabKey>("models");
const config = ref<AppConfig | null>(null);
const dirty = ref(false);
const saving = ref(false);
const notice = ref<{ type: "ok" | "warn" | "err"; text: string } | null>(null);

const hud = ref<HudPayload>({
  status: "idle",
  model_id: "",
  model_name: "",
  hotkey_slot: null,
  message: null,
  audio_level: 0,
  elapsed_ms: 0,
  live_text: "",
});
const history = ref<HistoryEntry[]>([]);

const unlisteners: UnlistenFn[] = [];

// A plain "Saved" goes away by itself. Warnings and errors stay until dismissed.
watch(notice, (current) => {
  if (current?.type !== "ok") return;
  setTimeout(() => {
    if (notice.value === current) notice.value = null;
  }, 2000);
});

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
    notice.value = { type: "err", text: `Could not load settings: ${String(err)}` };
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

const dictateLabel = computed(() => {
  if (hud.value.status === "recording") return "Stop and paste";
  if (hud.value.status === "transcribing") return "Transcribing...";
  return "Start dictation";
});

function onConfigDraftUpdate(next: AppConfig) {
  config.value = next;
  dirty.value = true;
  notice.value = null;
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
    notice.value = { type: "err", text: String(err) };
  }
}

async function onSave() {
  if (!config.value) return;
  saving.value = true;
  notice.value = null;

  try {
    const res = await saveConfig(config.value);
    config.value = res.config;
    dirty.value = false;
    if (res.warnings.length > 0) {
      notice.value = {
        type: "warn",
        text: `Saved, but some hotkeys are not working. ${res.warnings.join(". ")}`,
      };
    } else {
      notice.value = { type: "ok", text: "Saved" };
    }
  } catch (err) {
    notice.value = { type: "err", text: `Could not save: ${String(err)}` };
  } finally {
    saving.value = false;
  }
}

async function onDiscard() {
  try {
    config.value = await getConfig();
    dirty.value = false;
    notice.value = null;
  } catch (err) {
    notice.value = { type: "err", text: String(err) };
  }
}

async function onToggleDictation() {
  await toggleRecording();
}
</script>

<template>
  <div class="flex h-screen bg-canvas text-ink">
    <aside class="flex w-52 shrink-0 flex-col bg-sidebar p-3">
      <h1
        class="flex items-center gap-2 px-2 pb-5 pt-1.5 text-[15px] font-semibold tracking-tight"
      >
        <img :src="logo" alt="" class="h-6 w-6" />
        VoiceDrop
      </h1>

      <nav class="flex flex-col gap-0.5">
        <button
          v-for="tab in tabs"
          :key="tab.key"
          type="button"
          class="flex h-9 items-center gap-2.5 rounded-lg px-2.5 text-[13px] transition"
          :class="
            activeTab === tab.key
              ? 'bg-raised font-medium text-ink'
              : 'text-muted hover:bg-surface hover:text-ink'
          "
          :aria-current="activeTab === tab.key ? 'page' : undefined"
          @click="activeTab = tab.key"
        >
          <component :is="tab.icon" class="h-4 w-4" />
          {{ tab.label }}
        </button>
      </nav>

      <div class="mt-auto flex flex-col gap-3">
        <div class="px-2.5">
          <p class="text-xs text-faint">Model in use</p>
          <p class="mt-0.5 truncate text-[13px]" :title="activeModelName">{{ activeModelName }}</p>
        </div>

        <button
          type="button"
          class="btn w-full"
          :class="{ 'btn-primary': hud.status === 'recording' }"
          :disabled="!config || hud.status === 'transcribing'"
          @click="onToggleDictation"
        >
          <Square v-if="hud.status === 'recording'" class="h-3.5 w-3.5 fill-current" />
          <Mic v-else class="h-4 w-4" />
          {{ dictateLabel }}
        </button>

        <div class="flex min-h-5 justify-center">
          <KeyCaps v-if="config" :shortcut="config.hotkeys.dictation_shortcut" />
        </div>

        <p class="px-2.5 pb-1 text-center text-[11px] leading-relaxed text-faint">
          Stays in the system tray when you close this window
        </p>
      </div>
    </aside>

    <div class="flex min-w-0 flex-1 flex-col">
      <main class="min-h-0 flex-1 overflow-y-auto" :class="{ '[scrollbar-gutter:stable]': activeTab !== 'models' }">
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
          <HistoryTab
            v-else
            :history="history"
            :dictation-shortcut="config.hotkeys.dictation_shortcut"
          />
        </template>

        <div
          v-else-if="!notice"
          class="flex h-full items-center justify-center text-[13px] text-faint"
        >
          Loading settings...
        </div>
      </main>

      <!-- Only here when there is something to save or to say -->
      <footer
        v-if="dirty || notice"
        class="flex min-h-14 shrink-0 items-center gap-3 border-t border-line px-6 py-2.5"
        role="status"
      >
        <p
          class="flex min-w-0 flex-1 items-center gap-2 text-[13px]"
          :class="{
            'text-ok': notice?.type === 'ok',
            'text-warn': notice?.type === 'warn',
            'text-danger': notice?.type === 'err',
            'text-muted': !notice,
          }"
        >
          <Check v-if="notice?.type === 'ok'" class="h-4 w-4 shrink-0" />
          <span class="max-h-24 min-w-0 overflow-y-auto break-words">
            {{ notice?.text ?? "You have unsaved changes" }}
          </span>
        </p>

        <template v-if="dirty">
          <button type="button" class="btn btn-quiet" :disabled="saving" @click="onDiscard">
            Discard
          </button>
          <button type="button" class="btn btn-primary" :disabled="saving" @click="onSave">
            {{ saving ? "Saving..." : "Save" }}
          </button>
        </template>
        <button
          v-else-if="notice && notice.type !== 'ok'"
          type="button"
          class="btn btn-quiet px-2!"
          aria-label="Dismiss"
          @click="notice = null"
        >
          <X class="h-4 w-4" />
        </button>
      </footer>
    </div>
  </div>
</template>
