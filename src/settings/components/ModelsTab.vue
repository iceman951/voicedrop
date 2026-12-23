<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import LocalModelPanel from "./LocalModelPanel.vue";
import AdvancedSection from "./ui/AdvancedSection.vue";
import NumberField from "./ui/NumberField.vue";
import { shortcutKeys } from "../shortcuts";
import { useLocalModels } from "../useLocalModels";
import { Check, Eye, EyeOff, Loader2, Plus } from "lucide-vue-next";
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

const editor = ref<HTMLElement | null>(null);

function selectProfile(id: string) {
  if (editor.value) editor.value.scrollTop = 0;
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

type Preset =
  | "poopeyasr"
  | "pruksa"
  | "pathumma"
  | "openthai"
  | "visai"
  | "groq"
  | "openai"
  | "local_faster"
  | "local_mlx";

const presetGroups: { title: string; presets: { key: Preset; label: string }[] }[] = [
  {
    title: "On this computer",
    presets: [
      { key: "poopeyasr", label: "Paxa PoopeyASR" },
      { key: "pruksa", label: "Genius-Tree Pruksa v3.0" },
      { key: "pathumma", label: "Pathumma ASR Streaming" },
      { key: "openthai", label: "OpenThai ASR Edge" },
      { key: "visai", label: "VISAI OpenSpeech" },
    ],
  },
  {
    title: "Cloud, needs an API key",
    presets: [
      { key: "groq", label: "Groq Whisper" },
      { key: "openai", label: "OpenAI" },
    ],
  },
  {
    title: "Your own server",
    presets: [
      { key: "local_faster", label: "faster-whisper-server" },
      { key: "local_mlx", label: "mlx-whisper or whisper.cpp" },
    ],
  },
];

const addMenu = ref<HTMLElement | null>(null);
const addMenuOpen = ref(false);

function closeAddMenuOutside(event: PointerEvent) {
  if (!addMenu.value?.contains(event.target as Node)) addMenuOpen.value = false;
}
onMounted(() => document.addEventListener("pointerdown", closeAddMenuOutside));
onUnmounted(() => document.removeEventListener("pointerdown", closeAddMenuOutside));

function addPreset(preset: Preset) {
  addMenuOpen.value = false;
  const next = cloneConfig();
  const id = `${preset}-${Date.now().toString(36)}`;
  const slot = nextAvailableSlot(next.models);

  const templates: Record<Preset, Omit<ModelProfile, "id" | "hotkey_slot">> = {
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
    poopeyasr: {
      name: "Paxa PoopeyASR (on-device)",
      provider: "local_onnx",
      base_url: "",
      model: "paxa-poopeyasr-streaming",
      api_key: null,
      language: null,
      prompt: null,
      timeout_secs: 60,
    },
    pruksa: {
      name: "Genius-Tree Pruksa v3.0 (on-device)",
      provider: "local_onnx",
      base_url: "",
      model: "pruksa-streaming",
      api_key: null,
      language: null,
      prompt: null,
      timeout_secs: 60,
    },
    pathumma: {
      name: "Pathumma ASR Streaming (on-device)",
      provider: "local_onnx",
      base_url: "",
      model: "pathumma-streaming",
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
    model: val === "local_onnx" ? (localModels.value[0]?.id ?? "paxa-poopeyasr-streaming") : "",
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

function textOrNull(event: Event): string | null {
  const value = (event.target as HTMLInputElement).value;
  return value.trim() === "" ? null : value;
}

/** The hotkey for a slot, and the model that would lose it. */
function slotLabel(slot: number): string {
  const keys = shortcutKeys(`${props.config.hotkeys.slot_modifier}+${slot}`).join(" + ");
  const owner = props.config.models.find(
    (m) => m.hotkey_slot === slot && m.id !== selectedProfile.value?.id,
  );
  return owner ? `${keys} (now ${owner.name})` : keys;
}

function serverHost(model: ModelProfile): string {
  try {
    return new URL(model.base_url).hostname;
  } catch {
    return "";
  }
}

function whereItRuns(model: ModelProfile): string {
  if (model.provider === "local_onnx") return "On this computer";
  return serverHost(model) || "No server address";
}

/** What the user still has to do before this model can work, if we can tell. */
function missingSetup(model: ModelProfile): string | null {
  if (model.provider === "local_onnx") {
    const local = localModels.value.find((m) => m.id === model.model);
    return local && !local.installed ? "Not downloaded" : null;
  }
  const needsKey = ["api.groq.com", "api.openai.com"].includes(serverHost(model));
  return needsKey && !model.api_key ? "Needs an API key" : null;
}

const commonLanguages = [
  { code: "", label: "Detect automatically" },
  { code: "th", label: "Thai" },
  { code: "en", label: "English" },
  { code: "ja", label: "Japanese" },
  { code: "zh", label: "Chinese" },
  { code: "ko", label: "Korean" },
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
  <div class="flex h-full">
    <!-- Models to choose from -->
    <section class="flex w-60 shrink-0 flex-col border-r border-line">
      <header class="flex items-center justify-between py-5 pl-5 pr-3">
        <h2 class="text-lg font-semibold tracking-tight">Models</h2>

        <div ref="addMenu" class="relative" @keydown.esc="addMenuOpen = false">
          <button
            type="button"
            class="btn btn-quiet px-2.5!"
            aria-haspopup="true"
            :aria-expanded="addMenuOpen"
            @click="addMenuOpen = !addMenuOpen"
          >
            <Plus class="h-4 w-4" />
            Add
          </button>

          <div
            v-if="addMenuOpen"
            class="absolute right-0 top-full z-10 mt-1 w-52 rounded-xl border border-line bg-canvas p-1.5 shadow-lg shadow-black/10"
          >
            <template v-for="group in presetGroups" :key="group.title">
              <p class="px-2.5 pb-1 pt-2 text-xs text-faint">{{ group.title }}</p>
              <button
                v-for="preset in group.presets"
                :key="preset.key"
                type="button"
                class="block w-full rounded-lg px-2.5 py-1.5 text-left text-[13px] transition hover:bg-raised"
                @click="addPreset(preset.key)"
              >
                {{ preset.label }}
              </button>
            </template>
          </div>
        </div>
      </header>

      <ul class="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-2 pb-4">
        <li v-for="model in config.models" :key="model.id">
          <button
            type="button"
            class="flex w-full items-center gap-2 rounded-lg px-3 py-2.5 text-left transition"
            :class="selectedProfile?.id === model.id ? 'bg-raised' : 'hover:bg-surface'"
            :aria-current="selectedProfile?.id === model.id ? 'true' : undefined"
            @click="selectProfile(model.id)"
          >
            <span class="min-w-0 flex-1">
              <span class="block truncate text-[13px]" :title="model.name">{{ model.name }}</span>
              <span
                class="mt-0.5 block truncate text-xs"
                :class="missingSetup(model) ? 'text-warn' : 'text-faint'"
              >
                {{ missingSetup(model) ?? whereItRuns(model) }}
              </span>
            </span>
            <Check
              v-if="config.active_model_id === model.id"
              class="h-4 w-4 shrink-0 text-accent"
              aria-label="In use"
            />
          </button>
        </li>
      </ul>
    </section>

    <!-- The selected model -->
    <section v-if="selectedProfile" ref="editor" class="min-w-0 flex-1 overflow-y-auto">
      <div class="flex max-w-xl flex-col gap-5 px-6 py-5">
        <header class="flex min-h-9 items-center justify-between gap-4">
          <h3 class="min-w-0 truncate text-[15px] font-semibold" :title="selectedProfile.name">
            {{ selectedProfile.name }}
          </h3>
          <span
            v-if="config.active_model_id === selectedProfile.id"
            class="flex shrink-0 items-center gap-1.5 text-[13px] text-accent"
          >
            <Check class="h-4 w-4" />
            In use
          </span>
          <button
            v-else
            type="button"
            class="btn btn-primary"
            @click="emit('activate-model', selectedProfile.id)"
          >
            Use this model
          </button>
        </header>

        <LocalModelPanel v-if="selectedLocalModel" :model="selectedLocalModel" />

        <template v-if="selectedProfile.provider === 'openai_compat'">
          <label>
            <span class="field-label">API key</span>
            <span class="relative block">
              <input
                :type="showApiKey ? 'text' : 'password'"
                placeholder="Leave empty if your server needs none"
                autocomplete="off"
                :value="selectedProfile.api_key ?? ''"
                class="field pr-10!"
                @input="updateSelected('api_key', textOrNull($event))"
              />
              <button
                type="button"
                class="absolute inset-y-0 right-1 px-2 text-faint transition hover:text-ink"
                :aria-label="showApiKey ? 'Hide API key' : 'Show API key'"
                :title="showApiKey ? 'Hide API key' : 'Show API key'"
                @click="showApiKey = !showApiKey"
              >
                <EyeOff v-if="showApiKey" class="h-4 w-4" />
                <Eye v-else class="h-4 w-4" />
              </button>
            </span>
          </label>

          <label>
            <span class="field-label">Server address</span>
            <input
              type="url"
              placeholder="https://api.groq.com/openai/v1"
              :value="selectedProfile.base_url"
              class="field"
              @input="updateSelected('base_url', ($event.target as HTMLInputElement).value)"
            />
          </label>
        </template>

        <div class="grid grid-cols-2 gap-4">
          <label class="min-w-0">
            <span class="field-label">Model</span>
            <select
              v-if="selectedProfile.provider === 'local_onnx'"
              :value="selectedProfile.model"
              class="field"
              @change="
                patchSelected({ model: ($event.target as HTMLSelectElement).value, language: null })
              "
            >
              <option v-for="m in localModels" :key="m.id" :value="m.id">{{ m.name }}</option>
            </select>
            <input
              v-else
              type="text"
              placeholder="whisper-large-v3-turbo"
              :value="selectedProfile.model"
              class="field"
              @input="updateSelected('model', ($event.target as HTMLInputElement).value)"
            />
          </label>

          <label v-if="showLanguage" class="min-w-0">
            <span class="field-label">Language</span>
            <select :value="selectedProfile.language ?? ''" class="field" @change="onLanguageSelect">
              <option v-for="lang in languageOptions" :key="lang.code" :value="lang.code">
                {{ lang.label }}
              </option>
            </select>
          </label>

          <label class="min-w-0">
            <span class="field-label">Name</span>
            <input
              type="text"
              :value="selectedProfile.name"
              class="field"
              @input="updateSelected('name', ($event.target as HTMLInputElement).value)"
            />
          </label>

          <label class="min-w-0">
            <span class="field-label">Hotkey</span>
            <select :value="selectedProfile.hotkey_slot ?? ''" class="field" @change="onSlotChange">
              <option value="">None</option>
              <option v-for="n in 9" :key="n" :value="n">{{ slotLabel(n) }}</option>
            </select>
          </label>
        </div>

        <AdvancedSection>
          <div class="mt-4 flex flex-col gap-5">
            <label v-if="selectedProfile.provider === 'openai_compat'">
              <span class="field-label">Vocabulary hint</span>
              <input
                type="text"
                placeholder="Names and terms you often say: Tauri, Rust, TypeScript"
                :value="selectedProfile.prompt ?? ''"
                class="field"
                @input="updateSelected('prompt', textOrNull($event))"
              />
            </label>

            <div class="grid grid-cols-2 gap-4">
              <label class="min-w-0">
                <span class="field-label">Runs on</span>
                <select :value="selectedProfile.provider" class="field" @change="onProviderChange">
                  <option value="openai_compat">A server (OpenAI-compatible)</option>
                  <option value="local_onnx">This computer</option>
                </select>
              </label>

              <label v-if="selectedProfile.provider === 'openai_compat'" class="min-w-0">
                <span class="field-label">Give up after</span>
                <NumberField
                  :value="selectedProfile.timeout_secs"
                  :min="5"
                  :max="300"
                  unit="s"
                  @change="updateSelected('timeout_secs', $event)"
                />
              </label>
            </div>
          </div>
        </AdvancedSection>

        <footer class="border-t border-line pt-4">
          <div class="flex items-center justify-between">
            <button type="button" class="btn" :disabled="testing" @click="runConnectionTest">
              <Loader2 v-if="testing" class="h-4 w-4 animate-spin" />
              {{ testing ? "Testing..." : "Test model" }}
            </button>
            <button
              type="button"
              class="btn btn-quiet hover:text-danger!"
              :disabled="config.models.length <= 1"
              @click="deleteProfile(selectedProfile.id)"
            >
              Delete
            </button>
          </div>
          <p
            v-if="testResult"
            class="mt-3 break-words text-[13px] leading-relaxed"
            :class="testResult.ok ? 'text-ok' : 'text-danger'"
            role="status"
          >
            {{ testResult.message }}
          </p>
        </footer>
      </div>
    </section>
  </div>
</template>
