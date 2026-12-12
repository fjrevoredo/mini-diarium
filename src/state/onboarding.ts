import { createSignal } from 'solid-js';
import { activeJournalId } from './journals';

const storageKey = () => {
  const id = activeJournalId();
  return id ? `onboarding-shown-${id}` : 'onboarding-shown';
};

export type OnboardingMode = 'tour' | 'minimized' | 'dismissed';

let currentMode: OnboardingMode = 'dismissed';
let currentStep = 0;
const [modeSignal, setModeSignal] = createSignal<OnboardingMode>(currentMode);
const [stepSignal, setStepSignal] = createSignal(currentStep);
const onboardingMode = () => {
  modeSignal();
  return currentMode;
};
const onboardingStep = () => {
  stepSignal();
  return currentStep;
};
const setOnboardingMode = (mode: OnboardingMode) => {
  currentMode = mode;
  setModeSignal(mode);
};
const setOnboardingStep = (step: number) => {
  currentStep = step;
  setStepSignal(step);
};

export function startOnboarding(): void {
  setOnboardingStep(0);
  setOnboardingMode('tour');
}

export function showOnboardingIfFirstRun(): void {
  if (localStorage.getItem(storageKey()) !== 'true') {
    startOnboarding();
  }
}

export function nextStep(total: number): void {
  if (currentStep < total - 1) setOnboardingStep(currentStep + 1);
  else dismissOnboarding();
}

export function prevStep(): void {
  setOnboardingStep(Math.max(0, currentStep - 1));
}

export function minimizeOnboarding(): void {
  setOnboardingMode('minimized');
}

export function expandOnboarding(): void {
  setOnboardingStep(0);
  setOnboardingMode('tour');
}

export function dismissOnboarding(): void {
  localStorage.setItem(storageKey(), 'true');
  setOnboardingMode('dismissed');
}

export function replayOnboarding(): void {
  localStorage.removeItem(storageKey());
  setOnboardingStep(0);
  setOnboardingMode('tour');
}

export { onboardingMode, onboardingStep };
