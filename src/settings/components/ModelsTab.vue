<script setup lang="ts">
import { computed, ref } from "vue";
import LocalModelPanel from "./LocalModelPanel.vue";
import { useLocalModels } from "../useLocalModels";
import {
  Check,
  Cpu,
  Eye,
  EyeOff,
  Loader2,
  Plus,
  Server,
  Trash2,
  Wifi,
} from "lucide-vue-next";
import { testModelConnection } from "../../api";
import type { AppConfig, ModelProfile, ModelProvider } from "../../types";

const props = defineProps<{
  config: AppConfig;
}>();

const emit = defineEmits<{
  (e: "update:config", next: AppConfig): void;
  (e: "activate-model", modelId: string): void;
}>();

const { models: localModels } = useLocalModels();

const selectedId = ref<string>(props.config.active_model_id || props.config.models[0]?.id || "");
const showApiKey = ref(false);
const testing = ref(false);
const testResult = ref<{ ok: boolean; message: string } | null>(null);

const selectedProfile = computed<ModelProfile | null>(() => {
  return (
    props.config.models.find((m) => m.id === selectedId.value) ??
    props.config.models[0] ??
    null
  );
});

function cloneConfig(): AppConfig {
  return JSON.parse(JSON.stringify(props.config)) as AppConfig;
}

function selectProfile(id: string) {
  selectedId.value = id;
  showApiKey.value = false;
  testResult.value = null;
}

const selectedLocalModel = computed(() =>
  selectedProfile.value?.provider === "local_onnx"
    ? localModels.value.find((m) => m.id === selectedProfile.value?.model)
    : undefined,
);

function updateSelected<K extends keyof ModelProfile>(key: K, value: ModelProfile[K]) {
  patchSelected({ [key]: value } as Partial<ModelProfile>);
}

function patchSelected(patch: Partial<ModelProfile>) {
  const current = selectedProfile.value;
  if (!current) return;

  const next = cloneConfig();
  const idx = next.models.findIndex((m) => m.id === current.id);
  if (idx === -1) return;

  // Ensure hotkey_slot uniqueness across models
  if (typeof patch.hotkey_slot === "number") {
    for (const model of next.models) {
      if (model.id !== current.id && model.hotkey_slot === patch.hotkey_slot) {
        model.hotkey_slot = null;
      }
    }
  }

  Object.assign(next.models[idx], patch);
  testResult.value = null;
  emit("update:config", next);
}

function nextAvailableSlot(models: ModelProfile[]): number | null {
  const used = new Set(models.map((m) => m.hotkey_slot).filter((s): s is number => s !== null));
  for (let slot = 1; slot <= 9; slot++) {
    if (!used.has(slot)) return slot;
  }
  return null;
}

function addPreset(
  preset: "groq" | "openai" | "local_faster" | "local_mlx" | "openthai" | "visai",
) {
  const next = cloneConfig();
  const id = `${preset}-${Date.now().toString(36)}`;
  const slot = nextAvailableSlot(next.models);

  const templates: Record<typeof preset, Omit<ModelProfile, "id" | "hotkey_slot">> = {
    groq: {
      name: "Groq Whisper v3 Turbo",
      provider: "openai_compat",
      base_url: "https://api.groq.com/openai/v1",
      model: "whisper-large-v3-turbo",
      api_key: null,
      language: null,
      prompt: null,
      timeout_secs: 30,
    },
    openai: {
      name: "OpenAI GPT-4o Mini Transcribe",
      provider: "openai_compat",
      base_url: "https://api.openai.com/v1",
      model: "gpt-4o-mini-transcribe",
      api_key: null,
      language: null,
      prompt: null,
      timeout_secs: 30,
    },
    local_faster: {
      name: "Local faster-whisper-server",
      provider: "openai_compat",
      base_url: "http://127.0.0.1:8000/v1",
      model: "Systran/faster-whisper-large-v3",
      api_key: null,
      language: null,
      prompt: null,
      timeout_secs: 60,
    },
    local_mlx: {
      name: "Local mlx-whisper / whisper-server",
      provider: "openai_compat",
      base_url: "http://127.0.0.1:8080/v1",
      model: "mlx-community/whisper-large-v3-turbo",
      api_key: null,
      language: null,
      prompt: null,
      timeout_secs: 60,
    },
    openthai: {
      name: "OpenThai ASR Edge (on-device)",
      provider: "local_onnx",
      base_url: "",
      model: "openthai-asr-edge",
      api_key: null,
      language: null,
      prompt: null,
      timeout_secs: 60,
    },
    visai: {
      name: "VISAI OpenSpeech (on-device)",
      provider: "local_onnx",
      base_url: "",
      model: "visai-openspeech",
      api_key: null,
      language: null,
      prompt: null,
      timeout_secs: 60,
    },
  };

  const profile: ModelProfile = {
    id,
    hotkey_slot: slot,
    ...templates[preset],
  };

  next.models.push(profile);
  emit("update:config", next);
  selectProfile(id);
}

function deleteProfile(id: string) {
  if (props.config.models.length <= 1) return;
  const next = cloneConfig();
  next.models = next.models.filter((m) => m.id !== id);
  if (next.active_model_id === id && next.models.length > 0) {
    next.active_model_id = next.models[0].id;
  }
  emit("update:config", next);
  if (selectedId.value === id && next.models.length > 0) {
    selectProfile(next.models[0].id);
  }
}

async function runConnectionTest() {
  const profile = selectedProfile.value;
  if (!profile) return;

  testing.value = true;
  testResult.value = null;
  try {
    const msg = await testModelConnection(profile);
    testResult.value = { ok: true, message: msg };
  } catch (err) {
    testResult.value = { ok: false, message: String(err) };
  } finally {
    testing.value = false;
  }
}

function onProviderChange(event: Event) {
  const val = (event.target as HTMLSelectElement).value as ModelProvider;
  // An on-device profile names a catalog model; an API profile names whatever the server calls it.
  patchSelected({
    provider: val,
    model: val === "local_onnx" ? (localModels.value[0]?.id ?? "openthai-asr-edge") : "",
  });
}

function onSlotChange(event: Event) {
  const raw = (event.target as HTMLSelectElement).value;
  updateSelected("hotkey_slot", raw === "" ? null : Number(raw));
}

function onLanguageSelect(event: Event) {
  const raw = (event.target as HTMLSelectElement).value;
  updateSelected("language", raw === "" ? null : raw);
}

const commonLanguages = [
  { code: "", label: "Auto-detect (Thai / English / Mixed)" },
  { code: "th", label: "Thai (th)" },
  { code: "en", label: "English (en)" },
  { code: "ja", label: "Japanese (ja)" },
  { code: "zh", label: "Chinese (zh)" },
  { code: "ko", label: "Korean (ko)" },
];

const languageOptions = computed(() => {
  const supported = selectedLocalModel.value?.languages;
  if (!supported) return commonLanguages;
  return commonLanguages.filter((l) => l.code === "" || supported.includes(l.code));
});

/** Some on-device models take no language hint at all. */
const showLanguage = computed(() => selectedLocalModel.value?.languages.length !== 0);
</script>

<template>
  <div class="grid h-full grid-cols-12 gap-5">
    <!-- Left Column: Profile List + Presets -->
    <div class="col-span-5 flex flex-col gap-3">
      <div class="flex items-center justify-between">
        <div>
          <h2 class="text-sm font-semibold text-slate-100">Model Profiles</h2>
          <p class="text-xs text-slate-400">
            Switch instantly with
            <code class="rounded bg-slate-800 px-1 py-0.5 font-mono text-[11px] text-cyan-300">
              {{ config.hotkeys.slot_modifier }}+1..9
            </code>
          </p>
        </div>
      </div>

      <!-- Profile list -->
      <div class="flex max-h-[340px] flex-col gap-2 overflow-y-auto pr-1">
        <div
          v-for="model in config.models"
          :key="model.id"
          role="button"
          tabindex="0"
          @click="selectProfile(model.id)"
          @keydown.enter="selectProfile(model.id)"
          class="group flex cursor-pointer items-start justify-between rounded-xl border p-3 transition-all"
          :class="
            selectedProfile?.id === model.id
              ? 'border-cyan-500/60 bg-slate-900/90 shadow-sm'
              : 'border-slate-800/80 bg-slate-900/40 hover:border-slate-700 hover:bg-slate-900/70'
          "
        >
          <div class="min-w-0 flex-1 pr-2">
            <div class="flex items-center gap-2">
              <span
                v-if="model.hotkey_slot !== null"
                class="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-cyan-300"
              >
                #{{ model.hotkey_slot }}
              </span>
              <span class="truncate text-xs font-semibold text-slate-100">
                {{ model.name }}
              </span>
            </div>

            <div class="mt-1 flex items-center gap-1.5 text-[11px] text-slate-400">
              <Server v-if="model.provider === 'openai_compat'" class="h-3 w-3 shrink-0 text-cyan-400" />
              <Cpu v-else class="h-3 w-3 shrink-0 text-amber-400" />
              <span class="truncate font-mono">{{ model.model || "unspecified" }}</span>
            </div>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            <button
              v-if="config.active_model_id === model.id"
              type="button"
              class="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-300 ring-1 ring-emerald-500/40"
              title="Currently active dictation model"
            >
              <Check class="h-3 w-3" />
              Active
            </button>
            <button
              v-else
              type="button"
              @click.stop="emit('activate-model', model.id)"
              class="rounded-full border border-slate-700 px-2 py-0.5 text-[10px] font-medium text-slate-300 transition hover:border-cyan-500/60 hover:text-cyan-200"
            >
              Use
            </button>
          </div>
        </div>
      </div>

      <!-- Quick Add Presets -->
      <div class="rounded-xl border border-slate-800/80 bg-slate-900/40 p-3">
        <div class="mb-2 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-slate-400">
          <Plus class="h-3.5 w-3.5 text-cyan-400" />
          Add Profile Preset
        </div>
        <div class="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            @click="addPreset('openthai')"
            class="rounded-lg border border-amber-500/30 bg-slate-950/70 px-2.5 py-1.5 text-left text-xs text-slate-200 transition hover:border-amber-400/60 hover:text-amber-200"
          >
            OpenThai (on-device)
          </button>
          <button
            type="button"
            @click="addPreset('visai')"
            class="rounded-lg border border-amber-500/30 bg-slate-950/70 px-2.5 py-1.5 text-left text-xs text-slate-200 transition hover:border-amber-400/60 hover:text-amber-200"
          >
            VISAI (on-device)
          </button>
          <button
            type="button"
            @click="addPreset('groq')"
            class="rounded-lg border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-left text-xs text-slate-200 transition hover:border-cyan-500/50 hover:text-cyan-200"
          >
            Groq Whisper
          </button>
          <button
            type="button"
            @click="addPreset('openai')"
            class="rounded-lg border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-left text-xs text-slate-200 transition hover:border-cyan-500/50 hover:text-cyan-200"
          >
            OpenAI Audio
          </button>
          <button
            type="button"
            @click="addPreset('local_faster')"
            class="rounded-lg border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-left text-xs text-slate-200 transition hover:border-cyan-500/50 hover:text-cyan-200"
          >
            faster-whisper
          </button>
          <button
            type="button"
            @click="addPreset('local_mlx')"
            class="rounded-lg border border-slate-800 bg-slate-950/70 px-2.5 py-1.5 text-left text-xs text-slate-200 transition hover:border-cyan-500/50 hover:text-cyan-200"
          >
            mlx / whisper-srv
          </button>
        </div>
      </div>
    </div>

    <!-- Right Column: Profile Editor -->
    <div
      v-if="selectedProfile"
      class="col-span-7 flex flex-col gap-3.5 rounded-2xl border border-slate-800/90 bg-slate-900/50 p-4"
    >
      <div class="flex items-center justify-between border-b border-slate-800 pb-3">
        <div>
          <h3 class="text-sm font-semibold text-slate-100">{{ selectedProfile.name }}</h3>
          <p class="font-mono text-[11px] text-slate-500">ID: {{ selectedProfile.id }}</p>
        </div>
        <button
          type="button"
          :disabled="config.models.length <= 1"
          @click="deleteProfile(selectedProfile.id)"
          class="inline-flex items-center gap-1 rounded-lg border border-rose-500/30 bg-rose-500/10 px-2.5 py-1 text-xs font-medium text-rose-300 transition hover:bg-rose-500/20 disabled:cursor-not-allowed disabled:opacity-40"
        >
          <Trash2 class="h-3.5 w-3.5" />
          Delete
        </button>
      </div>

      <div class="grid grid-cols-2 gap-3">
        <label class="flex flex-col gap-1">
          <span class="text-xs font-medium text-slate-300">Display Name</span>
          <input
            type="text"
            :value="selectedProfile.name"
            @input="updateSelected('name', ($event.target as HTMLInputElement).value)"
            class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 text-xs text-slate-100 outline-none focus:border-cyan-500"
          />
        </label>

        <div class="grid grid-cols-2 gap-2">
          <label class="flex flex-col gap-1">
            <span class="text-xs font-medium text-slate-300">Provider</span>
            <select
              :value="selectedProfile.provider"
              @change="onProviderChange"
              class="rounded-lg border border-slate-700/80 bg-slate-950 px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-cyan-500"
            >
              <option value="openai_compat">OpenAI-Compat</option>
              <option value="local_onnx">On-device</option>
            </select>
          </label>

          <label class="flex flex-col gap-1">
            <span class="text-xs font-medium text-slate-300">Hotkey Slot</span>
            <select
              :value="selectedProfile.hotkey_slot ?? ''"
              @change="onSlotChange"
              class="rounded-lg border border-slate-700/80 bg-slate-950 px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-cyan-500"
            >
              <option value="">Unassigned</option>
              <option v-for="n in 9" :key="n" :value="n">Slot #{{ n }}</option>
            </select>
          </label>
        </div>
      </div>

      <label v-if="selectedProfile.provider === 'openai_compat'" class="flex flex-col gap-1">
        <span class="text-xs font-medium text-slate-300">Base URL</span>
        <input
          type="url"
          placeholder="https://api.groq.com/openai/v1 or http://127.0.0.1:8000/v1"
          :value="selectedProfile.base_url"
          @input="updateSelected('base_url', ($event.target as HTMLInputElement).value)"
          class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
        />
        <span class="text-[11px] text-slate-500">
          Appends <code class="text-slate-400">/audio/transcriptions</code> automatically unless already present (or <code class="text-slate-400">/inference</code>).
        </span>
      </label>

      <div class="grid grid-cols-2 gap-3">
        <label class="flex flex-col gap-1">
          <span class="text-xs font-medium text-slate-300">
            {{ selectedProfile.provider === "local_onnx" ? "Model" : "Model Identifier" }}
          </span>
          <select
            v-if="selectedProfile.provider === 'local_onnx'"
            :value="selectedProfile.model"
            @change="
              patchSelected({ model: ($event.target as HTMLSelectElement).value, language: null })
            "
            class="rounded-lg border border-slate-700/80 bg-slate-950 px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-cyan-500"
          >
            <option v-for="m in localModels" :key="m.id" :value="m.id">{{ m.name }}</option>
          </select>
          <input
            v-else
            type="text"
            placeholder="whisper-large-v3-turbo"
            :value="selectedProfile.model"
            @input="updateSelected('model', ($event.target as HTMLInputElement).value)"
            class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
          />
        </label>

        <label v-if="showLanguage" class="flex flex-col gap-1">
          <span class="text-xs font-medium text-slate-300">Language Hint</span>
          <select
            :value="selectedProfile.language ?? ''"
            @change="onLanguageSelect"
            class="rounded-lg border border-slate-700/80 bg-slate-950 px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-cyan-500"
          >
            <option v-for="lang in languageOptions" :key="lang.code" :value="lang.code">
              {{ lang.label }}
            </option>
          </select>
        </label>
      </div>

      <LocalModelPanel v-if="selectedLocalModel" :model="selectedLocalModel" />

      <label v-if="selectedProfile.provider === 'openai_compat'" class="flex flex-col gap-1">
        <span class="text-xs font-medium text-slate-300">
          API Key <span class="font-normal text-slate-500">(optional for local servers)</span>
        </span>
        <div class="relative flex items-center">
          <input
            :type="showApiKey ? 'text' : 'password'"
            placeholder="gsk_... / sk-... (leave blank for local ASR)"
            :value="selectedProfile.api_key ?? ''"
            @input="
              updateSelected(
                'api_key',
                ($event.target as HTMLInputElement).value.trim() === ''
                  ? null
                  : ($event.target as HTMLInputElement).value,
              )
            "
            class="w-full rounded-lg border border-slate-700/80 bg-slate-950 py-1.5 pl-3 pr-9 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
          />
          <button
            type="button"
            @click="showApiKey = !showApiKey"
            class="absolute right-2.5 text-slate-400 hover:text-slate-200"
            :title="showApiKey ? 'Hide API key' : 'Show API key'"
          >
            <EyeOff v-if="showApiKey" class="h-4 w-4" />
            <Eye v-else class="h-4 w-4" />
          </button>
        </div>
      </label>

      <div v-if="selectedProfile.provider === 'openai_compat'" class="grid grid-cols-12 gap-3">
        <label class="col-span-9 flex flex-col gap-1">
          <span class="text-xs font-medium text-slate-300">
            Context Prompt <span class="font-normal text-slate-500">(optional vocabulary hint)</span>
          </span>
          <input
            type="text"
            placeholder="e.g., Technical dictation mixing Thai and English terms (Tauri, Rust, TypeScript)"
            :value="selectedProfile.prompt ?? ''"
            @input="
              updateSelected(
                'prompt',
                ($event.target as HTMLInputElement).value.trim() === ''
                  ? null
                  : ($event.target as HTMLInputElement).value,
              )
            "
            class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 text-xs text-slate-100 outline-none focus:border-cyan-500"
          />
        </label>

        <label class="col-span-3 flex flex-col gap-1">
          <span class="text-xs font-medium text-slate-300">Timeout (s)</span>
          <input
            type="number"
            min="5"
            max="300"
            :value="selectedProfile.timeout_secs"
            @input="updateSelected('timeout_secs', Math.max(5, Number(($event.target as HTMLInputElement).value) || 30))"
            class="rounded-lg border border-slate-700/80 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-cyan-500"
          />
        </label>
      </div>

      <!-- Connection Test Bar -->
      <div class="mt-auto flex items-center justify-between gap-3 border-t border-slate-800 pt-3">
        <button
          type="button"
          :disabled="testing"
          @click="runConnectionTest"
          class="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800/80 px-3 py-1.5 text-xs font-medium text-slate-200 transition hover:border-cyan-500/50 hover:text-cyan-200 disabled:opacity-50"
        >
          <Loader2 v-if="testing" class="h-3.5 w-3.5 animate-spin" />
          <Wifi v-else class="h-3.5 w-3.5 text-cyan-400" />
          {{ selectedProfile.provider === "local_onnx" ? "Test Model" : "Test Endpoint" }}
        </button>

        <p
          v-if="testResult"
          class="truncate text-xs"
          :class="testResult.ok ? 'text-emerald-300' : 'text-orange-300'"
          :title="testResult.message"
        >
          {{ testResult.message }}
        </p>
      </div>
    </div>
  </div>
</template>
