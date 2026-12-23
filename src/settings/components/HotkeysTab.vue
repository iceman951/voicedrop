<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { getConfigPath, listAudioDevices, previewPill } from "../../api";
import type { AppConfig, AudioInputDevice, DictationMode } from "../../types";
import { shortcutKeys } from "../shortcuts";
import AdvancedSection from "./ui/AdvancedSection.vue";
import NumberField from "./ui/NumberField.vue";
import SettingRow from "./ui/SettingRow.vue";
import ShortcutField from "./ui/ShortcutField.vue";
import ToggleSwitch from "./ui/ToggleSwitch.vue";

const props = defineProps<{
  config: AppConfig;
}>();

const emit = defineEmits<{
  (e: "update:config", next: AppConfig): void;
}>();

const devices = ref<AudioInputDevice[]>([]);
const configPath = ref("");

const modes: { value: DictationMode; label: string; hint: string }[] = [
  { value: "toggle", label: "Press", hint: "Press to start, press again to stop and paste" },
  { value: "push_to_talk", label: "Hold", hint: "Hold while you speak, let go to paste" },
];
const selectedMode = computed(() =>
  modes.find((mode) => mode.value === props.config.hotkeys.dictation_mode),
);

/** A saved microphone that is unplugged, so the list can still show what is selected. */
const missingDevice = computed(() => {
  const saved = props.config.audio.input_device;
  return saved && !devices.value.some((dev) => dev.name === saved) ? saved : null;
});

async function refreshDevices() {
  try {
    devices.value = await listAudioDevices();
  } catch {
    devices.value = [];
  }
}

onMounted(async () => {
  refreshDevices();
  try {
    configPath.value = await getConfigPath();
  } catch {
    // The path is only informative, so the row stays hidden.
  }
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

const slotModifierOptions = [
  "Ctrl+Alt",
  "CommandOrControl+Alt",
  "Alt+Shift",
  "Ctrl+Shift",
];
</script>

<template>
  <div class="mx-auto flex max-w-2xl flex-col gap-8 px-6 py-6">
    <h2 class="text-lg font-semibold tracking-tight">Hotkeys & Audio</h2>

    <section>
      <h3 class="text-xs text-faint">Dictation</h3>
      <div class="mt-1 divide-y divide-line">
        <SettingRow as="div" title="Hotkey" hint="Works in any app">
          <ShortcutField
            class="w-60!"
            label="dictation hotkey"
            :shortcut="config.hotkeys.dictation_shortcut"
            @change="updateHotkey('dictation_shortcut', $event)"
          />
        </SettingRow>

        <SettingRow as="div" title="How to record" :hint="selectedMode?.hint">
          <span class="flex rounded-lg bg-raised p-0.5" role="group" aria-label="How to record">
            <button
              v-for="mode in modes"
              :key="mode.value"
              type="button"
              class="h-8 rounded-md px-3 text-[13px] transition"
              :class="
                config.hotkeys.dictation_mode === mode.value
                  ? 'bg-canvas text-ink shadow-sm'
                  : 'text-muted hover:text-ink'
              "
              :aria-pressed="config.hotkeys.dictation_mode === mode.value"
              @click="updateHotkey('dictation_mode', mode.value)"
            >
              {{ mode.label }}
            </button>
          </span>
        </SettingRow>

        <SettingRow title="Microphone">
          <select
            :value="config.audio.input_device ?? ''"
            class="field w-60!"
            @focus="refreshDevices"
            @change="
              updateAudio('input_device', ($event.target as HTMLSelectElement).value || null)
            "
          >
            <option value="">System default</option>
            <option v-for="dev in devices" :key="dev.name" :value="dev.name">
              {{ dev.name }}
            </option>
            <option v-if="missingDevice" :value="missingDevice">
              {{ missingDevice }} (not connected)
            </option>
          </select>
        </SettingRow>
      </div>
    </section>

    <section>
      <h3 class="text-xs text-faint">Switching models</h3>
      <div class="mt-1 divide-y divide-line">
        <SettingRow as="div" title="Next model">
          <ShortcutField
            class="w-60!"
            label="next model hotkey"
            :shortcut="config.hotkeys.cycle_model_shortcut"
            @change="updateHotkey('cycle_model_shortcut', $event)"
          />
        </SettingRow>

        <SettingRow title="Pick a model by number" hint="Set each model's number in Models">
          <select
            :value="config.hotkeys.slot_modifier"
            class="field w-60!"
            @change="updateHotkey('slot_modifier', ($event.target as HTMLSelectElement).value)"
          >
            <option v-for="mod in slotModifierOptions" :key="mod" :value="mod">
              {{ shortcutKeys(mod).join(" + ") }} + 1 to 9
            </option>
          </select>
        </SettingRow>
      </div>
    </section>

    <section>
      <h3 class="text-xs text-faint">Pasting</h3>
      <div class="mt-1 divide-y divide-line">
        <SettingRow
          title="Keep my clipboard"
          hint="Puts back the text or image you had copied before"
        >
          <ToggleSwitch
            :checked="config.paste.preserve_clipboard"
            @change="updatePaste('preserve_clipboard', $event)"
          />
        </SettingRow>

        <SettingRow title="Add a space after the text">
          <ToggleSwitch
            :checked="config.paste.trailing_space"
            @change="updatePaste('trailing_space', $event)"
          />
        </SettingRow>
      </div>
    </section>

    <AdvancedSection>
      <div class="mt-2 divide-y divide-line">
        <SettingRow title="Shortest recording" hint="Anything shorter counts as an accidental tap">
          <NumberField
            class="w-28!"
            :value="config.audio.min_duration_ms"
            :min="100"
            :max="3000"
            :step="50"
            unit="ms"
            @change="updateAudio('min_duration_ms', $event)"
          />
        </SettingRow>

        <SettingRow title="Wait before pasting" hint="Raise this if text sometimes fails to paste">
          <NumberField
            class="w-28!"
            :value="config.paste.pre_delay_ms"
            :min="0"
            :max="500"
            :step="10"
            unit="ms"
            @change="updatePaste('pre_delay_ms', $event)"
          />
        </SettingRow>

        <SettingRow
          title="Wait before restoring the clipboard"
          hint="Raise this if your old clipboard is pasted instead"
        >
          <NumberField
            class="w-28!"
            :value="config.paste.restore_delay_ms"
            :min="20"
            :max="1000"
            :step="10"
            unit="ms"
            @change="updatePaste('restore_delay_ms', $event)"
          />
        </SettingRow>

        <SettingRow as="div" title="Show the floating status for" hint="After switching models">
          <span class="flex items-center gap-2">
            <button type="button" class="btn btn-quiet" @click="previewPill()">Preview</button>
            <NumberField
              class="w-28!"
              aria-label="Show the floating status for"
              :value="config.hud.model_switch_toast_ms"
              :min="500"
              :max="8000"
              :step="100"
              unit="ms"
              @change="updateHud('model_switch_toast_ms', $event)"
            />
          </span>
        </SettingRow>

        <div v-if="configPath" class="py-3">
          <p class="text-[13px]">Settings file</p>
          <p class="mt-0.5 select-all break-all text-xs text-faint">{{ configPath }}</p>
        </div>
      </div>
    </AdvancedSection>
  </div>
</template>
