import { describe, it, expect } from 'vitest';
import {
  ANONYMOUS_FEEDBACK_URL,
  BUG_REPORT_URL,
  FEATURE_REQUEST_URL,
  FEEDBACK_EMAIL,
  buildFeedbackMailto,
} from './feedback-links';

describe('feedback-links', () => {
  it('points the issue links at the repo issue templates', () => {
    expect(BUG_REPORT_URL).toBe(
      'https://github.com/fjrevoredo/mini-diarium/issues/new?template=bug_report.md',
    );
    expect(FEATURE_REQUEST_URL).toBe(
      'https://github.com/fjrevoredo/mini-diarium/issues/new?template=feature_request.md',
    );
  });

  it('sends no data in the anonymous feedback link', () => {
    const url = new URL(ANONYMOUS_FEEDBACK_URL);
    expect(url.href).toBe('https://fenmark.app/feedback/');
    expect(url.search).toBe('');
    expect(url.hash).toBe('');
  });

  it('builds a mailto link with the version in an encoded subject', () => {
    expect(buildFeedbackMailto('0.7.4')).toBe(
      `mailto:${FEEDBACK_EMAIL}?subject=Fenmark%20feedback%20(v0.7.4)`,
    );
  });

  it('omits the version when it is empty', () => {
    expect(buildFeedbackMailto('')).toBe('mailto:minidiarium@gmail.com?subject=Fenmark%20feedback');
  });
});
