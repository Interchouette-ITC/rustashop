<script setup>
import { useInstallFlow } from './composables/useInstallFlow.js';
import WelcomeStep from './steps/WelcomeStep.vue';
import DatabaseStep from './steps/DatabaseStep.vue';
import ConfirmStep from './steps/ConfirmStep.vue';
import DoneStep from './steps/DoneStep.vue';

const {
  step,
  status,
  error,
  wipeConfirmed,
  result,
  busy,
  db,
  dbCheck,
  wipeRequired,
  goDatabase,
  goWelcome,
  goConfirm,
  checkDb,
  complete,
} = useInstallFlow();
</script>

<template>
  <main class="wrap">
    <Transition name="fade" mode="out-in">
      <WelcomeStep
        v-if="step === 0"
        key="welcome"
        :wipe-required="wipeRequired"
        :status-loaded="!!status"
        @next="goDatabase"
      />
      <DatabaseStep
        v-else-if="step === 1"
        key="database"
        :db="db"
        :db-check="dbCheck"
        :busy="busy"
        :error="error"
        @back="goWelcome"
        @check="checkDb"
        @next="goConfirm"
      />
      <ConfirmStep
        v-else-if="step === 2"
        key="confirm"
        :wipe-required="wipeRequired"
        :wipe-confirmed="wipeConfirmed"
        :busy="busy"
        :error="error"
        @update:wipe-confirmed="wipeConfirmed = $event"
        @back="goDatabase"
        @finish="complete"
      />
      <DoneStep v-else key="done" :result="result" />
    </Transition>
  </main>
</template>
