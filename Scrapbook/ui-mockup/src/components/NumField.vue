<script setup>
defineProps({
  label: String,
  unit: String,
  modelValue: Number,
  tag: String,
  step: { type: [Number, String], default: 0.1 },
});
const emit = defineEmits(['update:modelValue']);
function onInput(e) {
  const v = e.target.value;
  emit('update:modelValue', v === '' ? NaN : Number(v));
}
</script>

<template>
  <label class="field">
    <span class="lbl">{{ label }}</span>
    <input
      type="number"
      :step="step"
      :value="Number.isFinite(modelValue) ? modelValue : ''"
      @input="onInput"
    />
    <span class="unit">{{ unit }}</span>
    <span v-if="tag" class="tag" :class="tag">{{ tag }}</span>
  </label>
</template>
