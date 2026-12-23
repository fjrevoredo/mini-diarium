import { Show } from 'solid-js';
import { useI18n } from '../../i18n';
import { jobProgress, jobState } from '../../state/jobs';
import { preferences } from '../../state/preferences';
import { formatBytes } from './image-picker-shared';

interface JobProgressProps {
  /** The text for screen readers and for the time before the first numbers. */
  label: string;
}

/** The progress of the running import or export. */
export default function JobProgress(props: JobProgressProps) {
  const t = useI18n();

  const count = (value: number) => value.toLocaleString(preferences().language);

  /** 0 to 100, or `undefined` while the size of the work is not known. */
  const percent = () => {
    const now = jobProgress();
    if (!now) return undefined;
    const [done, total] =
      now.bytes_total > 0
        ? [now.bytes_read, now.bytes_total]
        : [now.entries_done, now.entries_total];
    return total > 0 ? Math.min(100, Math.floor((done / total) * 100)) : undefined;
  };

  const entries = (done: number, total: number) =>
    total > 0
      ? t('jobs.progressEntriesOf', { count: count(done), total: count(total) })
      : t('jobs.progressEntries', { count: count(done) });

  return (
    <div class="mb-4" data-testid="job-progress">
      <p class="mb-2 text-sm text-secondary" role="status">
        {jobState() === 'stopping' ? t('jobs.stopping') : props.label}
      </p>
      <div
        class="h-2 w-full overflow-hidden rounded-full bg-tertiary"
        role="progressbar"
        aria-label={props.label}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent()}
      >
        <div
          class={`h-full rounded-full bg-interactive ${percent() === undefined ? 'w-full animate-pulse' : ''}`}
          style={percent() === undefined ? undefined : { width: `${percent()}%` }}
        />
      </div>
      <Show when={jobProgress()}>
        {(now) => (
          <p class="mt-2 flex justify-between text-xs text-tertiary">
            <span>{entries(now().entries_done, now().entries_total)}</span>
            <Show when={now().bytes_total > 0}>
              <span>
                {t('jobs.progressBytes', {
                  read: formatBytes(now().bytes_read),
                  total: formatBytes(now().bytes_total),
                })}
              </span>
            </Show>
          </p>
        )}
      </Show>
    </div>
  );
}
