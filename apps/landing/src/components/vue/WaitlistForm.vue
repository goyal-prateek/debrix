<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import { useForm } from "vee-validate";
import { toTypedSchema } from "@vee-validate/zod";
import {
  FRAMEWORK_OPTIONS,
  FRAMEWORK_OTHER,
  toWaitlistPayload,
  waitlistSchema,
} from "@/lib/waitlist-schema";
import {
  DEFAULT_DEBRIX_API_BASE_URL,
  joinDebrixApiUrl,
} from "@/lib/debrix-api";

const props = withDefaults(
  defineProps<{
    initialEmail?: string;
    idPrefix?: string;
  }>(),
  {
    idPrefix: "waitlist",
  },
);

const emit = defineEmits<{
  success: [];
}>();

type FieldName =
  | "email"
  | "building"
  | "frameworks"
  | "frameworkOther"
  | "debuggingPain"
  | "designPartnerInterview";

const step = ref(1);
const submitted = ref(false);
const serverError = ref("");
const forceEmailStep = ref(false);
const touched = reactive<Partial<Record<FieldName, boolean>>>({});

const TOTAL_STEPS = 3;
const PAIN_MIN = 10;
const PAIN_MAX = 2000;
const WAITLIST_API_URL = joinDebrixApiUrl(
  (import.meta.env.PUBLIC_DEBRIX_API_BASE_URL as string | undefined)?.trim() ||
    DEFAULT_DEBRIX_API_BASE_URL,
  "waitlist",
);
const fieldIds = {
  email: `${props.idPrefix}-email`,
  building: `${props.idPrefix}-building`,
  frameworkOther: `${props.idPrefix}-framework-other`,
  debuggingPain: `${props.idPrefix}-pain`,
};

type WaitlistApiResponse = {
  ok?: boolean;
  error?: string;
  message?: string;
  detail?: string;
  fieldErrors?: Record<string, string | string[]>;
};

const FIELD_STEPS: Record<FieldName, number> = {
  email: 1,
  building: 1,
  frameworks: 1,
  frameworkOther: 1,
  debuggingPain: 2,
  designPartnerInterview: 3,
};

const {
  defineField,
  handleSubmit,
  errors,
  isSubmitting,
  values,
  setFieldValue,
  setFieldError,
  validateField,
} = useForm({
  validationSchema: toTypedSchema(waitlistSchema),
  validateOnMount: false,
  initialValues: {
    email: props.initialEmail?.trim() ?? "",
    building: "",
    frameworks: [] as string[],
    frameworkOther: "",
    debuggingPain: "",
    designPartnerInterview: undefined as boolean | undefined,
  },
});

watch(
  () => props.initialEmail,
  (next) => {
    if (next?.trim()) setFieldValue("email", next.trim());
  },
);

const [email, emailAttrs] = defineField("email", {
  validateOnBlur: false,
  validateOnChange: false,
  validateOnModelUpdate: false,
});
const [building, buildingAttrs] = defineField("building", {
  validateOnBlur: false,
  validateOnChange: false,
  validateOnModelUpdate: false,
});
const [frameworkOther, frameworkOtherAttrs] = defineField("frameworkOther", {
  validateOnBlur: false,
  validateOnChange: false,
  validateOnModelUpdate: false,
});
const [debuggingPain, debuggingPainAttrs] = defineField("debuggingPain", {
  validateOnBlur: false,
  validateOnChange: false,
  validateOnModelUpdate: false,
});
const [frameworksModel] = defineField<string[]>("frameworks", {
  validateOnBlur: false,
  validateOnChange: false,
  validateOnModelUpdate: false,
});

const showOther = computed(() =>
  (frameworksModel.value ?? []).includes(FRAMEWORK_OTHER),
);

const needsEmailStep = computed(
  () => forceEmailStep.value || !props.initialEmail?.trim(),
);

const painLength = computed(() => (values.debuggingPain ?? "").length);

function selectInterview(value: boolean) {
  // Set value first; clear any stale schema error before markTouched so it cannot flash.
  setFieldValue("designPartnerInterview", value, false);
  setFieldError("designPartnerInterview", undefined);
  markTouched("designPartnerInterview");
  void validateField("designPartnerInterview");
}

watch(frameworksModel, (next, prev) => {
  markTouched("frameworks");
  if (prev?.includes(FRAMEWORK_OTHER) && !next?.includes(FRAMEWORK_OTHER)) {
    setFieldValue("frameworkOther", "");
  }
});

function markTouched(field: FieldName) {
  touched[field] = true;
}

function showError(field: FieldName) {
  return Boolean(touched[field] && errors.value[field]);
}

function fieldError(field: FieldName) {
  return showError(field) ? errors.value[field] : undefined;
}

function isFieldName(field: string): field is FieldName {
  return field in FIELD_STEPS;
}

function applyServerFieldErrors(
  fieldErrors: WaitlistApiResponse["fieldErrors"],
): string | undefined {
  if (!fieldErrors) return undefined;

  let firstError: string | undefined;
  let firstErrorStep = TOTAL_STEPS;

  for (const [field, value] of Object.entries(fieldErrors)) {
    const message = Array.isArray(value) ? value[0] : value;
    if (!message) continue;

    firstError ??= message;
    if (!isFieldName(field)) continue;

    if (field === "email") forceEmailStep.value = true;
    markTouched(field);
    setFieldError(field, message);
    firstErrorStep = Math.min(firstErrorStep, FIELD_STEPS[field]);
  }

  if (firstErrorStep < TOTAL_STEPS) step.value = firstErrorStep;
  return firstError;
}

async function validateStep(current: number): Promise<boolean> {
  const fields: FieldName[] = [];

  if (current === 1) {
    if (needsEmailStep.value) fields.push("email");
    fields.push("building", "frameworks");
    if (showOther.value) fields.push("frameworkOther");
  } else if (current === 2) {
    fields.push("debuggingPain");
  } else if (current === 3) {
    fields.push("designPartnerInterview");
  }

  let ok = true;
  for (const field of fields) {
    markTouched(field);
    const result = await validateField(field);
    if (!result.valid) ok = false;
  }
  return ok;
}

async function goNext() {
  if (!(await validateStep(step.value))) return;
  if (step.value < TOTAL_STEPS) step.value += 1;
}

function goBack() {
  serverError.value = "";
  if (step.value > 1) step.value -= 1;
}

const onSubmit = handleSubmit(async (formValues) => {
  if (!(await validateStep(3))) return;
  serverError.value = "";
  try {
    const res = await fetch(WAITLIST_API_URL, {
      method: "POST",
      credentials: "omit",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify(toWaitlistPayload(formValues)),
    });

    const data = (await res.json().catch(() => ({}))) as WaitlistApiResponse;

    if (!res.ok || !data.ok) {
      const fieldErrorMessage = applyServerFieldErrors(data.fieldErrors);
      serverError.value =
        data.error ??
        data.message ??
        data.detail ??
        fieldErrorMessage ??
        "Could not join the waitlist. Please try again shortly.";
      return;
    }

    submitted.value = true;
    emit("success");
  } catch {
    serverError.value =
      "Could not join the waitlist. Please try again shortly.";
  }
});

const fieldClass =
  "box-border min-h-11 w-full rounded-md border border-input bg-background px-3 py-2.5 text-base leading-normal outline-none transition-[box-shadow,border-color] duration-200 ring-verify focus-visible:border-verify focus-visible:ring-2 disabled:opacity-60 sm:text-sm";

const labelClass = "block text-sm font-medium text-foreground";
const errorClass = "mt-1 text-sm text-destructive";

const stepTitle = computed(() => {
  if (step.value === 1) return "About your agent";
  if (step.value === 2) return "Your debugging pain";
  return "One last question";
});
</script>

<template>
  <div v-if="submitted" class="motion-fade-in space-y-2" role="status">
    <p class="text-base font-medium text-foreground">You’re on the list.</p>
    <p class="text-sm text-muted-foreground">
      We’ll reach out as we open the next onboarding batch.
    </p>
  </div>

  <form v-else class="space-y-5" @submit.prevent="onSubmit" novalidate>
    <div class="flex items-center justify-between gap-3">
      <div>
        <p
          class="font-mono text-[11px] tracking-wide text-muted-foreground uppercase"
        >
          Step {{ step }} of {{ TOTAL_STEPS }}
        </p>
        <p class="mt-0.5 text-sm font-medium text-foreground">
          {{ stepTitle }}
        </p>
      </div>
      <p
        v-if="values.email"
        class="truncate text-xs text-muted-foreground"
        :title="values.email"
      >
        {{ values.email }}
      </p>
    </div>

    <div v-show="step === 1" class="space-y-5">
      <div v-if="needsEmailStep">
        <label :class="labelClass" :for="fieldIds.email">Work email</label>
        <input
          :id="fieldIds.email"
          v-model="email"
          v-bind="emailAttrs"
          type="email"
          name="email"
          autocomplete="email"
          placeholder="Enter your email"
          :class="[fieldClass, 'mt-1.5']"
          :disabled="isSubmitting"
          @blur="
            markTouched('email');
            validateField('email');
          "
        />
        <p v-if="fieldError('email')" :class="errorClass" role="alert">
          {{ fieldError("email") }}
        </p>
      </div>

      <div>
        <label :class="labelClass" :for="fieldIds.building">
          What are you building?
        </label>
        <input
          :id="fieldIds.building"
          v-model="building"
          v-bind="buildingAttrs"
          type="text"
          name="building"
          maxlength="200"
          placeholder="e.g. customer support agent, research assistant…"
          :class="[fieldClass, 'mt-1.5']"
          :disabled="isSubmitting"
          @blur="
            markTouched('building');
            validateField('building');
          "
        />
        <p v-if="fieldError('building')" :class="errorClass" role="alert">
          {{ fieldError("building") }}
        </p>
      </div>

      <fieldset>
        <legend :class="labelClass">
          Which AI framework(s) are you using?
        </legend>
        <div class="mt-2 grid gap-2 sm:grid-cols-2">
          <label
            v-for="option in FRAMEWORK_OPTIONS"
            :key="option"
            class="flex cursor-pointer items-start gap-2 rounded-md border border-transparent px-1 py-1 text-sm text-foreground/90 hover:bg-muted/60"
          >
            <input
              v-model="frameworksModel"
              type="checkbox"
              class="mt-0.5 size-4 cursor-pointer accent-[var(--verify)]"
              :value="option"
              :disabled="isSubmitting"
            />
            <span>{{ option }}</span>
          </label>
        </div>
        <p v-if="fieldError('frameworks')" :class="errorClass" role="alert">
          {{ fieldError("frameworks") }}
        </p>

        <div v-if="showOther" class="mt-3">
          <label :class="labelClass" :for="fieldIds.frameworkOther">
            Other framework
          </label>
          <input
            :id="fieldIds.frameworkOther"
            v-model="frameworkOther"
            v-bind="frameworkOtherAttrs"
            type="text"
            name="frameworkOther"
            maxlength="120"
            placeholder="Which one?"
            :class="[fieldClass, 'mt-1.5']"
            :disabled="isSubmitting"
            @blur="
              markTouched('frameworkOther');
              validateField('frameworkOther');
            "
          />
          <p
            v-if="fieldError('frameworkOther')"
            :class="errorClass"
            role="alert"
          >
            {{ fieldError("frameworkOther") }}
          </p>
        </div>
      </fieldset>
    </div>

    <div v-show="step === 2" class="space-y-5">
      <div>
        <label :class="labelClass" :for="fieldIds.debuggingPain">
          Biggest debugging pain today?
        </label>
        <textarea
          :id="fieldIds.debuggingPain"
          v-model="debuggingPain"
          v-bind="debuggingPainAttrs"
          name="debuggingPain"
          rows="5"
          :maxlength="PAIN_MAX"
          placeholder="What’s hardest about debugging your agents right now?"
          :class="[fieldClass, 'mt-1.5 min-h-28 resize-y']"
          :disabled="isSubmitting"
          @blur="
            markTouched('debuggingPain');
            validateField('debuggingPain');
          "
        />
        <div class="mt-1 flex items-start justify-between gap-3">
          <p
            v-if="fieldError('debuggingPain')"
            :class="errorClass"
            role="alert"
          >
            {{ fieldError("debuggingPain") }}
          </p>
          <span v-else />
          <p
            class="ml-auto shrink-0 text-xs tabular-nums"
            :class="
              painLength < PAIN_MIN || painLength > PAIN_MAX
                ? 'text-destructive'
                : 'text-muted-foreground'
            "
          >
            {{ painLength }} / {{ PAIN_MAX }}
          </p>
        </div>
      </div>
    </div>

    <div v-show="step === 3" class="space-y-5">
      <fieldset>
        <legend :class="labelClass">
          Open to a 15-minute call about how you debug agents?
        </legend>
        <div
          class="mt-3 flex gap-2"
          role="radiogroup"
          aria-label="Debugging workflow call"
        >
          <button
            type="button"
            class="inline-flex min-h-11 flex-1 cursor-pointer items-center justify-center rounded-md border px-4 text-sm font-medium transition-colors duration-150 disabled:opacity-60"
            :class="
              values.designPartnerInterview === true
                ? 'border-verify bg-verify/10 text-foreground'
                : 'border-border bg-background text-muted-foreground hover:bg-muted/60'
            "
            :aria-pressed="values.designPartnerInterview === true"
            :disabled="isSubmitting"
            @click="selectInterview(true)"
          >
            Yes
          </button>
          <button
            type="button"
            class="inline-flex min-h-11 flex-1 cursor-pointer items-center justify-center rounded-md border px-4 text-sm font-medium transition-colors duration-150 disabled:opacity-60"
            :class="
              values.designPartnerInterview === false
                ? 'border-verify bg-verify/10 text-foreground'
                : 'border-border bg-background text-muted-foreground hover:bg-muted/60'
            "
            :aria-pressed="values.designPartnerInterview === false"
            :disabled="isSubmitting"
            @click="selectInterview(false)"
          >
            No
          </button>
        </div>
        <p
          v-if="fieldError('designPartnerInterview')"
          :class="errorClass"
          role="alert"
        >
          {{ fieldError("designPartnerInterview") }}
        </p>
      </fieldset>
    </div>

    <p v-if="serverError" class="text-sm text-destructive" role="alert">
      {{ serverError }}
    </p>

    <div class="flex flex-wrap items-center gap-3 pt-1">
      <button
        v-if="step > 1"
        type="button"
        class="inline-flex min-h-11 cursor-pointer items-center justify-center rounded-md border border-border px-4 text-sm font-medium transition-colors hover:bg-muted disabled:opacity-60"
        :disabled="isSubmitting"
        @click="goBack"
      >
        Back
      </button>

      <button
        v-if="step < TOTAL_STEPS"
        type="button"
        class="inline-flex min-h-11 flex-1 cursor-pointer items-center justify-center rounded-md bg-verify px-5 text-sm font-medium text-verify-foreground transition-opacity hover:opacity-90 disabled:opacity-60 sm:flex-none"
        :disabled="isSubmitting"
        @click="goNext"
      >
        Continue
      </button>

      <button
        v-else
        type="submit"
        class="inline-flex min-h-11 flex-1 cursor-pointer items-center justify-center rounded-md bg-verify px-5 text-sm font-medium text-verify-foreground transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-60 sm:flex-none"
        :disabled="isSubmitting"
      >
        {{ isSubmitting ? "Joining…" : "Join waitlist" }}
      </button>
    </div>
  </form>
</template>
