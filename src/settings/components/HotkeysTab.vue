<script setup lang="ts">
import { onMounted, ref } from "vue";
import { Eye, Keyboard, Mic, RefreshCw } from "lucide-vue-next";
import { listAudioDevices, previewPill } from "../../api";
import type { AppConfig, AudioInputDevice, DictationMode } from "../../types";

const props = defineProps<{
  config: AppConfig;
}>();

const emit = defineEmits<{
  (e: "update:config", next: AppConfig): void;
}>();

const devices = ref<AudioInputDevice[]>([]);
const loadingDevices = ref(false);
const recordingField = ref<"dictation_shortcut" | "cycle_model_shortcut" | null>(null);

async function refreshDevices() {
  loadingDevices.value = true;
  try {
    devices.value = await listAudioDevices();
  } catch {
    devices.value = [];
  } finally {
    loadingDevices.value = false;
  }
}

onMounted(() => {
  refreshDevices();
});

function cloneConfig(): AppConfig {
  return JSON.parse(JSON.stringify(props.config)) as AppConfig;
}

function updateHotkey<K extends keyof AppConfig["hotkeys"]>(
  key: K,
  value: AppConfig["hotkeys"][K],
) {
  const next = cloneConfig();
  next.hotkeys[key] = value;
  emit("update:config", next);
}

function updateAudio<K extends keyof AppConfig["audio"]>(
  key: K,
  value: AppConfig["audio"][K],
) {
  const next = cloneConfig();
  next.audio[key] = value;
  emit("update:config", next);
}

function updatePaste<K extends keyof AppConfig["paste"]>(
  key: K,
  value: AppConfig["paste"][K],
) {
  const next = cloneConfig();
  next.paste[key] = value;
  emit("update:config", next);
}

function updateHud<K extends keyof AppConfig["hud"]>(
  key: K,
  value: AppConfig["hud"][K],
) {
  const next = cloneConfig();
  next.hud[key] = value;
  emit("update:config", next);
}

function setMode(mode: DictationMode) {
  updateHotkey("dictation_mode", mode);
}

function formatKeyEvent(e: KeyboardEvent): string | null {
  const ignoreOnlyModifiers = ["Control", "Shift", "Alt", "Meta"];
  if (ignoreOnlyModifiers.includes(e.key)) {
    return null;
  }

  const parts: string[] = [];
  if (e.ctrlKey && !e.metaKey) parts.push("Ctrl");
  if (e.metaKey) parts.push("Super");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");

  if (parts.length === 0) {
    return null;
  }

  let keyName = e.code;
  if (keyName === "Space") {
    keyName = "Space";
  } else if (keyName.startsWith("Key")) {
    keyName = keyName.slice(3);
  } else if (keyName.startsWith("Digit")) {
    keyName = keyName.slice(5);
  }

  parts.push(keyName);
  return parts.join("+");
}

function onShortcutKeydown(
  field: "dictation_shortcut" | "cycle_model_shortcut",
  event: KeyboardEvent,
) {
  if (recordingField.value !== field) return;
  event.preventDefault();
  event.stopPropagation();

  if (event.key === "Escape") {
    recordingField.value = null;
    return;
  }

  const combo = formatKeyEvent(event);
  if (combo) {
    updateHotkey(field, combo);
    recordingField.value = null;
  }
}

const slotModifierOptions = [
  "Ctrl+Alt",
  "CommandOrControl+Alt",
  "Alt+Shift",
  "Ctrl+Shift",
];
</script>

<template>
  <div class="grid grid-cols-12 gap-5">
    <!-- Left: Global Hotkeys & Dictation Mode -->
    <div class="col-span-6 flex flex-col gap-4 rounded-2xl border border-slate-800/90 bg-slate-900/50 p-4">
      <div class="flex items-center gap-2 border-b border-slate-800 pb-2.5">
        <Keyboard class="h-4 w-4 text-cyan-400" />
        <h2 class="text-sm font-semibold text-slate-100">Global Hotkeys</h2>
      </div>

      <!-- Mode Selector -->
      <div class="flex flex-col gap-1.5">
        <span class="text-xs font-medium text-slate-300">Dictation Mode</span>
        <div class="grid grid-cols-2 gap-2">
          <button
            type="button"
            @click="setMode('toggle')"
            class="rounded-xl border p-2.5 text-left transition"
            :class="
              config.hotkeys.dictation_mode === 'toggle'
                ? 'border-cyan-500/70 bg-cyan-500/10 text-cyan-100'
                : 'border-slate-800 bg-slate-950/60 text-slate-400 hover:border-slate-700'
            "
          >
            <div class="text-xs font-semibold">Toggle-to-Record</div>
            <div class="mt-0.5 text-[11px] opacity-80">Press once to start, press again to paste</div>
          </button>

          <button
            type="button"
            @click="setMode('push_to_talk')"
            class="rounded-xl border p-2.5 text-left transition"
            :class="
              config.hotkeys.dictation_mode === 'push_to_talk'
                ? 'border-cyan-500/70 bg-cyan-500/10 text-cyan-100'
                : 'border-slate-800 bg-slate-950/60 text-slate-400 hover:border-slate-700'
            "
          >
            <div class="text-xs font-semibold">Push-to-Talk</div>
            <div class="mt-0.5 text-[11px] opacity-80">Hold hotkey to speak, release to transcribe</div>
          </button>
        </div>
      </div>

      <!-- Dictation Shortcut -->
      <div class="flex flex-col gap-1">
        <span class="text-xs font-medium text-slate-300">Dictation Hotkey</span>
        <div class="flex gap-2">
          <input
            type="text"
            :value="config.hotkeys.dictation_shortcut"
            @input="updateHotkey('dictation_shortcut', ($event.target as HTMLInputElement).value)"
            @keydown="onShortcutKeydown('dictation_shortcut', $event)"
            class="flex-1 rounded-lg border bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none"
            :class="
              recordingField === 'dictation_shortcut'
                ? 'border-rose-500 ring-1 ring-rose-500/50'
                : 'border-slate-700/80 focus:border-cyan-500'
            "
          />
          <button
            type="button"
            @click="
              recordingField =
                recordingField === 'dictation_shortcut' ? null : 'dictation_shortcut'
            "
            class="rounded-lg border px-3 py-1.5 text-xs font-medium transition"
            :class="
              recordingField === 'dictation_shortcut'
                ? 'border-rose-500/60 bg-rose-500/15 text-rose-200'
                : 'border-slate-700 bg-slate-800 text-slate-200 hover:border-cyan-500/50'
            "
          >
            {{ recordingField === "dictation_shortcut" ? "Press keys..." : "Record" }}
          </button>
        </div>
      </div>

      <!-- Cycle Model Shortcut -->
      <div class="flex flex-col gap-1">
        <span class="text-xs font-medium text-slate-300">Cycle Active Model Hotkey</span>
        <div class="flex gap-2">
          <input
            type="text"
            :value="config.hotkeys.cycle_model_shortcut"
            @input="updateHotkey('cycle_model_shortcut', ($event.target as HTMLInputElement).value)"
            @keydown="onShortcutKeydown('cycle_model_shortcut', $event)"
            class="flex-1 rounded-lg border bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none"
            :class="
              recordingField === 'cycle_model_shortcut'
                ? 'border-rose-500 ring-1 ring-rose-500/50'
                : 'border-slate-700/80 focus:border-cyan-500'
            "
          />
          <button
            type="button"
            @click="
              recordingField =
                recordingField === 'cycle_model_shortcut' ? null : 'cycle_model_shortcut'
            "
            class="rounded-lg border px-3 py-1.5 text-xs font-medium transition"
            :class="
              recordingField === 'cycle_model_shortcut'
                ? 'border-rose-500/60 bg-rose-500/15 text-rose-200'
                : 'border-slate-700 bg-slate-800 text-slate-200 hover:border-cyan-500/50'
            "
          >
            {{ recordingField === "cycle_model_shortcut" ? "Press keys..." : "Record" }}
          </button>
        </div>
      </div>

      <!-- Direct Model Slot Modifier -->
      <label class="flex flex-col gap-1">
        <span class="text-xs font-medium text-slate-300">Direct Model Slot Prefix (1..9)</span>
        <select
          :value="config.hotkeys.slot_modifier"
          @change="updateHotkey('slot_modifier', ($event.target as HTMLSelectElement).value)"
          class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
        >
          <option v-for="mod in slotModifierOptions" :key="mod" :value="mod">
            {{ mod }} + 1..9
          </option>
        </select>
      </label>

      <!-- HUD Toast Timing -->
      <div class="mt-auto flex items-center justify-between border-t border-slate-800 pt-3">
        <div class="flex items-center gap-3">
          <label class="flex items-center gap-1.5 text-xs text-slate-400">
            Toast (ms)
            <input
              type="number"
              min="500"
              max="8000"
              step="100"
              :value="config.hud.model_switch_toast_ms"
              @input="
                updateHud(
                  'model_switch_toast_ms',
                  Math.max(500, Number(($event.target as HTMLInputElement).value) || 1800),
                )
              "
              class="w-20 rounded-md border border-slate-700 bg-slate-950 px-2 py-1 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
            />
          </label>
        </div>

        <button
          type="button"
          @click="previewPill()"
          class="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800/80 px-3 py-1.5 text-xs font-medium text-slate-200 transition hover:border-cyan-500/50 hover:text-cyan-200"
        >
          <Eye class="h-3.5 w-3.5 text-cyan-400" />
          Preview HUD Pill
        </button>
      </div>
    </div>

    <!-- Right: Microphone & Paste Injection -->
    <div class="col-span-6 flex flex-col gap-4 rounded-2xl border border-slate-800/90 bg-slate-900/50 p-4">
      <div class="flex items-center justify-between border-b border-slate-800 pb-2.5">
        <div class="flex items-center gap-2">
          <Mic class="h-4 w-4 text-emerald-400" />
          <h2 class="text-sm font-semibold text-slate-100">Audio & Paste Injection</h2>
        </div>
        <button
          type="button"
          @click="refreshDevices"
          class="inline-flex items-center gap-1 rounded-md border border-slate-700 px-2 py-1 text-[11px] text-slate-300 hover:border-cyan-500/50"
          title="Refresh microphone list"
        >
          <RefreshCw class="h-3 w-3" :class="{ 'animate-spin': loadingDevices }" />
          Refresh
        </button>
      </div>

      <!-- Microphone Dropdown -->
      <label class="flex flex-col gap-1">
        <span class="text-xs font-medium text-slate-300">Input Microphone (Resampled to 16 kHz Mono WAV)</span>
        <select
          :value="config.audio.input_device ?? ''"
          @change="
            updateAudio(
              'input_device',
              ($event.target as HTMLSelectElement).value === ''
                ? null
                : ($event.target as HTMLSelectElement).value,
            )
          "
          class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 text-xs text-slate-100 outline-none focus:border-cyan-500"
        >
          <option value="">System Default Microphone</option>
          <option v-for="dev in devices" :key="dev.name" :value="dev.name">
            {{ dev.name }}{{ dev.is_default ? " (Default)" : "" }}
          </option>
        </select>
      </label>

      <label class="flex flex-col gap-1">
        <span class="text-xs font-medium text-slate-300">Minimum Recording Duration (ms)</span>
        <input
          type="number"
          min="100"
          max="3000"
          step="50"
          :value="config.audio.min_duration_ms"
          @input="
            updateAudio(
              'min_duration_ms',
              Math.max(100, Number(($event.target as HTMLInputElement).value) || 250),
            )
          "
          class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
        />
        <span class="text-[11px] text-slate-500">Accidental taps shorter than this are discarded.</span>
      </label>

      <!-- Paste Delays -->
      <div class="grid grid-cols-2 gap-3 pt-1">
        <label class="flex flex-col gap-1">
          <span class="text-xs font-medium text-slate-300">Pre-Paste Delay (ms)</span>
          <input
            type="number"
            min="0"
            max="500"
            step="10"
            :value="config.paste.pre_delay_ms"
            @input="
              updatePaste(
                'pre_delay_ms',
                Math.max(0, Number(($event.target as HTMLInputElement).value) || 50),
              )
            "
            class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
          />
          <span class="text-[11px] text-slate-500">Default: 50ms before Ctrl/Cmd+V</span>
        </label>

        <label class="flex flex-col gap-1">
          <span class="text-xs font-medium text-slate-300">Restore Clipboard Delay (ms)</span>
          <input
            type="number"
            min="20"
            max="1000"
            step="10"
            :value="config.paste.restore_delay_ms"
            @input="
              updatePaste(
                'restore_delay_ms',
                Math.max(20, Number(($event.target as HTMLInputElement).value) || 120),
              )
            "
            class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
          />
          <span class="text-[11px] text-slate-500">Default: 120ms after paste</span>
        </label>
      </div>

      <!-- Checkboxes -->
      <div class="flex flex-col gap-2.5 pt-1">
        <label class="flex cursor-pointer items-center gap-2.5 text-xs text-slate-200">
          <input
            type="checkbox"
            :checked="config.paste.preserve_clipboard"
            @change="updatePaste('preserve_clipboard', ($event.target as HTMLInputElement).checked)"
            class="h-4 w-4 rounded border-slate-700 bg-slate-950 accent-cyan-500"
          />
          Restore previous clipboard contents after pasting (text & images)
        </label>

        <label class="flex cursor-pointer items-center gap-2.5 text-xs text-slate-200">
          <input
            type="checkbox"
            :checked="config.paste.trailing_space"
            @change="updatePaste('trailing_space', ($event.target as HTMLInputElement).checked)"
            class="h-4 w-4 rounded border-slate-700 bg-slate-950 accent-cyan-500"
          />
          Append trailing space after pasted dictation
        </label>
      </div>
    </div>
  </div>
</template>
