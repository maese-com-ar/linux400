"""Exercise branch and tag jobs, GitHub drafts and station handoff entirely offline."""
from contextlib import redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from urllib.parse import parse_qs

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'ci'))
import channel_job as job
import release_pipeline as pipeline
import serve_channel as station

SHA = 'a' * 40
TAG = 'v0.3.0-alfa.3'
DIGEST = 'sha256:' + 'd' * 64


class Offline(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(patch.object(subprocess, 'Popen', side_effect=AssertionError('Unexpected command')))
        self.enterContext(patch.dict(os.environ, HOME=str(self.root), DOCKERHUB_USERNAME='acastiglia',
                                     DOCKERHUB_TOKEN='synthetic', GH_TOKEN='fixture'))


class Events(Offline):
    def event(self, mode, *, protected='true', **changes):
        ref = 'refs/heads/develop' if mode == 'candidate' else 'refs/tags/' + TAG
        event = dict(ref=ref, repository=dict(id=job.REPO_ID), sender=dict(id=job.OWNER_ID),
                     created=mode == 'release', forced=False, deleted=False, after=SHA)
        path = self.root / 'event.json'
        path.write_text(json.dumps({**event, **changes}))
        env = dict(GITHUB_JOB=mode, GITHUB_REF=ref, GITHUB_SHA=SHA, GITHUB_WORKFLOW_SHA=SHA,
                   GITHUB_WORKFLOW_REF=f'{job.REPO}/{job.FLOW}@{ref}', GITHUB_REF_PROTECTED=protected,
                   GITHUB_REPOSITORY=job.REPO, GITHUB_EVENT_PATH=str(path), GITHUB_EVENT_NAME='push',
                   GITHUB_TRIGGERING_ACTOR=job.OWNER)
        with (patch.dict(os.environ, env), patch.object(job, 'versions', return_value=('0.3.0', TAG[1:])),
              patch.object(Path, 'read_text', return_value=SHA + '\n'), redirect_stdout(io.StringIO())):
            job.main(mode)
        return json.loads((self.root / 'result.json').read_bytes())

    def test_only_tag_creation_publishes(self):
        receipt = dict(tag=TAG, source=SHA)
        with (patch.object(job, 'verify_merge') as merge, patch.object(job, 'tags', return_value=[]),
              patch.object(job, 'publish', return_value=receipt) as publish):
            self.assertEqual(self.event('candidate'), dict(**receipt, branch='develop'))
            publish.assert_not_called()
            self.assertEqual(self.event('release', protected='True'), receipt)
            publish.assert_called_once_with(job.parse_tag(TAG), SHA, job.INPUT)
            self.assertEqual(merge.call_count, 2)

    def test_closed_pull_lookup_still_requires_the_exact_merged_head(self):
        head = 'b' * 40
        pr = dict(number=41, merge_commit_sha=SHA, merged_at='2026-12-27', base=dict(ref='develop'),
                  head=dict(sha=head, ref=job.WIP, repo=dict(full_name=job.REPO)))
        replies = [dict(object=dict(type='commit', sha=SHA)),
                   dict(parents=[{}, dict(sha=head)], commit=dict(verification=dict(verified=True))),
                   [], [pr], dict(merged=True, merged_by=dict(id=job.OWNER_ID))]
        with patch.object(job, 'api', side_effect=replies) as api:
            job.verify_merge('develop', SHA)
        endpoint = api.call_args_list[3].args[0]
        self.assertTrue(endpoint.startswith('pulls?'))
        query = parse_qs(endpoint.split('?', 1)[1])
        self.assertEqual(query['head'], ['maese-com-ar:' + job.WIP])
        self.assertEqual(query['state'], ['closed'])
        self.assertEqual(query['base'], ['develop'])
        pr['head']['sha'] = 'c' * 40
        with patch.object(job, 'api', side_effect=replies), self.assertRaises(ValueError):
            job.verify_merge('develop', SHA)

    def test_untrusted_or_reused_events_fail_before_mutation(self):
        with patch.object(job, 'verify_merge') as merge, patch.object(job, 'publish') as publish:
            for mode, changes in [('candidate', dict(created=True)), ('candidate', dict(after='b' * 40)),
                                  ('release', dict(created=False)), ('release', dict(forced=True)),
                                  ('release', dict(deleted=True)), ('release', dict(protected='false')),
                                  ('release', dict(sender=dict(id=1))), ('release', dict(repository=dict(id=2)))]:
                with self.subTest(changes=changes), self.assertRaises(ValueError):
                    self.event(mode, **changes)
            merge.assert_not_called()
            publish.assert_not_called()


class Publication(Offline):
    def setUp(self):
        super().setUp()
        self.draft = None
        self.trace = []
        self.receipt = dict(source=SHA, assets={'SHA256SUMS': 'e' * 64, 'site.tar': 'f' * 64}, docker=DIGEST)
        self.enterContext(patch.object(job, 'gh', side_effect=self.gh))
        self.enterContext(patch.object(job, 'api', side_effect=self.api))
        self.enterContext(patch.object(job, 'inspect_package', return_value=self.receipt))
        self.signature = self.enterContext(patch.object(job, 'signed_tag'))
        self.enterContext(patch.object(job, 'tags', return_value=[]))
        self.merge = self.enterContext(patch.object(job, 'verify_merge'))
        self.enterContext(patch.object(subprocess, 'run', side_effect=self.docker))

    def gh(self, *args):
        if args[0] == 'api':
            self.assertIn('--paginate', args)
            return json.dumps(self.draft) if self.draft else ''
        self.assertIn(job.REPO, args)
        if args[:2] == ('release', 'create'):
            self.assertIn('--verify-tag', args)
            self.assertIn('--draft', args)
            self.assertIsNone(self.draft)
            self.draft = dict(id=77, tag_name=args[2], draft=True, prerelease='--prerelease' in args,
                              body=args[args.index('--notes') + 1].replace('\n', '\r\n') + '\r\n', assets=[])
            self.trace.append('draft')
        else:
            self.assertEqual(args[:3], ('release', 'upload', self.draft['tag_name']))
            self.assertNotIn('--clobber', args)
            self.assertTrue(self.draft['draft'])
            name = Path(args[-1]).name
            self.draft['assets'].append(dict(name=name, state='uploaded',
                                             digest='sha256:' + self.receipt['assets'][name]))
            self.trace.append(name)

    def api(self, path, *args):
        if path == 'releases?per_page=100':
            return [self.draft]
        self.assertEqual(path, 'releases/77')
        if args:
            self.assertIn('PATCH', args)
            self.assertIn('draft=false', args)
            self.assertIn('make_latest=' + ('false' if self.draft['prerelease'] else 'legacy'), args)
            self.draft['draft'] = False
            self.trace.append('public')
        return self.draft

    def docker(self, cmd, **opts):
        self.assertEqual(cmd[-6:-4], ['push', str(self.root / 'image.tar')])
        self.assertEqual(cmd[-3:-1], [SHA, DIGEST])
        self.assertNotIn('GH_TOKEN', opts['env'])
        self.assertNotIn('synthetic', str(cmd))
        self.assertTrue(opts['check'])
        self.trace.append(cmd[-1])

    def test_numbered_image_before_publication_and_aliases_after(self):
        for tag, aliases in [(TAG, ['alfa', 'preview']), ('v0.3.0-beta.2', ['beta']),
                             ('v0.3.0', ['latest']), ('v0.3.0-ga', ['latest'])]:
            with self.subTest(tag=tag):
                self.draft, self.trace = None, []
                rel = job.parse_tag(tag)
                self.assertEqual(job.publish(rel, SHA, self.root), self.receipt)
                self.signature.assert_called_with(rel, SHA, hashlib.sha256(job.encode(self.receipt)).hexdigest())
                self.assertEqual(self.trace, ['draft', 'SHA256SUMS', 'site.tar', rel.version, 'public', *aliases])
                self.assertEqual(self.draft['prerelease'], rel.channel != 'ga')

    def test_resume_only_missing_draft_assets_and_reject_rewritten_notes(self):
        rel = job.parse_tag(TAG)
        job.upload(rel, self.receipt, self.root)
        self.trace.clear()
        self.draft['assets'].pop()
        self.assertEqual(job.upload(rel, self.receipt, self.root), (77, True))
        self.assertEqual(self.trace, ['site.tar'])
        self.draft['body'] = 'changed'
        with self.assertRaisesRegex(ValueError, 'Unexpected existing release'):
            job.upload(rel, self.receipt, self.root)
        self.assertEqual(self.trace, ['site.tar'])

    def test_changed_digest_prevents_any_docker_push_or_publication(self):
        rel = job.parse_tag(TAG)
        job.upload(rel, self.receipt, self.root)
        self.trace.clear()
        self.draft['assets'][0]['digest'] = 'sha256:' + '0' * 64
        with self.assertRaisesRegex(ValueError, 'digest mismatch'):
            job.publish(rel, SHA, self.root)
        self.assertTrue(self.draft['draft'])
        self.assertFalse(self.trace)

    def test_bad_signature_or_advanced_branch_never_moves_aliases(self):
        rel = job.parse_tag(TAG)
        self.signature.side_effect = ValueError('Invalid pin')
        with self.assertRaises(ValueError):
            job.publish(rel, SHA, self.root)
        self.assertIsNone(self.draft)
        self.signature.side_effect = None
        self.merge.side_effect = ValueError('Branch advanced')
        with self.assertRaises(ValueError):
            job.publish(rel, SHA, self.root)
        self.assertEqual(self.trace, ['draft', 'SHA256SUMS', 'site.tar', rel.version])
        self.assertTrue(self.draft['draft'])


class Handoff(Offline):
    def test_resume_requires_verified_local_tag_and_unchanged_pin(self):
        opts = SimpleNamespace(candidate=self.root / 'candidate.json', repo=self.root, package=self.root)
        opts.candidate.write_bytes(job.encode(dict(result=dict(source=SHA, tag=TAG), run='42-3')))
        receipt = {'source': SHA, 'docker': DIGEST}
        pin = hashlib.sha256(job.encode(receipt)).hexdigest()
        message = f'Waimanu {TAG}\n\nArtifacts-SHA256: {pin}'
        for text in [message, message + 'changed']:
            with (self.subTest(text=text), patch.object(station, 'source_checks'),
                  patch.object(station, 'api', side_effect=[dict(conclusion='success'), dict(object=dict(sha=SHA))]),
                  patch.object(station, 'approved_run', return_value=True),
                  patch.object(station, 'inspect_package', return_value=receipt),
                  patch.object(station, 'git', side_effect=['', TAG, '', SHA, text, '']) as git,
                  redirect_stdout(io.StringIO())):
                if text == message:
                    station.sign(opts)
                else:
                    with self.assertRaisesRegex(ValueError, 'Conflicting local release tag'):
                        station.sign(opts)
                commands = [c.args[1] for c in git.call_args_list]
                self.assertEqual(commands[:5], ['ls-remote', 'tag', 'verify-tag', 'rev-parse', 'for-each-ref'])
                self.assertEqual(git.call_args_list[1].args[2], '--list')
                self.assertEqual(commands[5:], ['push'] if text == message else [])

    def test_pending_binds_runner_to_exact_attempt_and_job(self):
        for ref, title in [('develop', 'Prepare release tag'), (TAG, 'Publish validated tag')]:
            run = dict(event='push', path=job.FLOW, head_sha=SHA, repository=dict(id=job.REPO_ID),
                       head_repository=dict(id=job.REPO_ID), actor=dict(id=job.OWNER_ID),
                       triggering_actor=dict(id=job.OWNER_ID), head_branch=ref, id=42, run_attempt=3,
                       status='queued')
            labels = ['Linux', 'ARM64', 'self-hosted', 'waimanu-release', 'run-42-3']
            active = dict(status='queued', labels=labels, name=title)

            def pending(runs, jobs):
                with patch.object(station, 'api', side_effect=[dict(workflow_runs=runs), dict(jobs=jobs)]):
                    return station.pending(SHA, ref)

            self.assertEqual(pending([run], [active]), '42-3')
            self.assertIsNone(pending([run], []))
            self.assertIsNone(pending([{**run, 'status': 'completed'}], [active]))
            for runs, jobs in [([run, run], [active]), ([run], [active, active]),
                               ([run], [{**active, 'name': 'other'}]), ([run], [{**active, 'labels': labels[:-1]}])]:
                with self.assertRaises(ValueError):
                    pending(runs, jobs)

    def test_pipeline_requires_qualified_site_and_matching_publish_receipt_before_deploy(self):
        opt = SimpleNamespace(state=self.root, repo=self.root, station=self.root, oracle='fixture')
        work = self.root / SHA
        work.mkdir()
        (work / 'candidate.json').write_bytes(job.encode(dict(result=dict(source=SHA, tag=TAG))))
        (work / 'site.tar').write_bytes(b'changed')
        (work / 'qualified').write_text('incorrect')
        (work / 'published.json').write_bytes(job.encode(dict(result=dict(tag='other'))))
        with (patch.object(pipeline, 'source_checks'), patch.object(pipeline, 'git', return_value=SHA),
              patch.object(pipeline, 'prepare', return_value=work) as prepare,
              patch.object(pipeline, 'inspect_package', return_value=dict(tag=TAG)),
              patch.object(pipeline, 'deploy') as deploy, patch.object(pipeline, 'run') as run):
            with self.assertRaisesRegex(ValueError, 'Library changed'):
                pipeline.pipeline(opt, 'develop', SHA)
            prepare.assert_not_called()
            (work / 'qualified').write_text(job.file_hash(work / 'site.tar'))
            with self.assertRaisesRegex(ValueError, 'Published files differ'):
                pipeline.pipeline(opt, 'develop', SHA)
            deploy.assert_not_called()
            run.assert_not_called()
            self.assertFalse((work / 'complete').exists())
            (work / 'published.json').write_bytes(job.encode(dict(result=dict(tag=TAG))))
            pipeline.pipeline(opt, 'develop', SHA)
            deploy.assert_called_once_with(opt.oracle, SHA, work, self.root / 'library', job.parse_tag(TAG))
            run.assert_called_once()
            self.assertEqual(run.call_args.args[2].name, 'retire_previews.py')
            self.assertIn(TAG, run.call_args.args)
            self.assertEqual((work / 'complete').read_text().strip(), TAG)


if __name__ == '__main__':
    unittest.main()
