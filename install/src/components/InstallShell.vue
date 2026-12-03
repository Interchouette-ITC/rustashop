<script setup>
defineProps({
  title: { type: String, required: true },
});
</script>

<template>
  <section class="card">
    <h1>{{ title }}</h1>
    <slot />
    <div v-if="$slots.actions" class="actions">
      <slot name="actions" />
    </div>
  </section>
</template>
