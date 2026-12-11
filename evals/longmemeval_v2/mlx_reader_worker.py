"""Optional offline Apple Silicon backend behind the portable owned-pipe protocol."""
import argparse
import json
import os
from pathlib import Path
import sys

from .inference_attempts import completion_body
from .source_references import unique_object


class FiniteChoiceTokens:
    """All registered token paths remain available; no answer-dependent branch."""
    def __init__(self, paths, eos):
        self.eos = set(eos)
        self.root = {}
        if not paths or not self.eos:
            raise ValueError('nonempty choices and EOS required')
        for path in paths:
            if not path or any(type(t) is not int or t < 0 or t in self.eos for t in path):
                raise ValueError('choice must contain ordinary token ids')
            node = self.root
            for token in path:
                node = node.setdefault(token, {})
            node[None] = True

    def allowed(self, generated):
        node = self.root
        ended = False
        for token in generated:
            if token in self.eos and (ended or None in node):
                ended = True
                continue
            if ended or token not in node:
                raise ValueError('generation left the registered finite grammar')
            node = node[token]
        return self.eos if ended else {token for token in node if token is not None} | (self.eos if None in node else set())


def finite_choice_processor(tokenizer, choices, prompt_tokens, max_tokens):
    """Optional native adapter: mask syntax only; retain every enum branch."""
    paths = []
    for choice in choices:
        text = json.dumps(choice, separators=(',', ':'), ensure_ascii=True)
        ids = tokenizer.encode(text, add_special_tokens=False)
        if tokenizer.decode(ids) != text or len(ids) + 1 > max_tokens:
            raise ValueError('finite selector choice cannot round-trip within budget')
        paths.append(ids)
    grammar = FiniteChoiceTokens(paths, tokenizer.eos_token_ids)
    def constrain(tokens, logits):
        import mlx.core as mx
        allowed = sorted(grammar.allowed(tokens.tolist()[prompt_tokens:]))
        mask = mx.any(mx.arange(logits.shape[-1])[:, None] == mx.array(allowed)[None, :], axis=1)
        return mx.where(mask, logits, -float('inf'))
    return constrain


def serve(source, output, *, model, complete, reasoning=False, intent_first=False):
    if type(reasoning) is not bool or type(intent_first) is not bool or reasoning and intent_first:
        raise ValueError('reasoning profile must be boolean')
    allowed = ((True, 1024), (False, 256)) if intent_first else ((reasoning, 1024 if reasoning else 256),)
    def emit(value):
        output.write(json.dumps(value, allow_nan=False) + '\n')
        output.flush()
    emit({'event': 'ready', 'model': model})
    seen = set()
    for line in source:
        envelope = json.loads(line, object_pairs_hook=unique_object)
        if (not isinstance(envelope, dict) or set(envelope) != {'id', 'request'}
                or type(envelope['id']) is not int or envelope['id'] <= 0
                or envelope['id'] in seen):
            raise ValueError('invalid or repeated request identity')
        seen.add(envelope['id'])
        request = envelope['request']
        extra = request.get('extra_body') if isinstance(request, dict) else None
        template = extra.get('chat_template_kwargs') if isinstance(extra, dict) else None
        thinking = template.get('enable_thinking') if isinstance(template, dict) else None
        expected_extra = {'chat_template_kwargs': {'enable_thinking': thinking}}
        if isinstance(extra, dict) and 'response_format' in extra:
            from .intent_bound_reader import selector_format
            if not intent_first or thinking is not False:
                raise ValueError('structured selector requires registered intent profile')
            expected_extra['response_format'] = selector_format()
        if (not isinstance(request, dict)
                or set(request) != {'model', 'messages', 'temperature', 'max_completion_tokens', 'timeout', 'extra_body'}
                or request['model'] != model or request['temperature'] != 0
                or type(request['max_completion_tokens']) is not int
                or (thinking, request['max_completion_tokens']) not in allowed or request['timeout'] != 60
                or json.dumps(extra, sort_keys=True) != json.dumps(expected_extra, sort_keys=True)
                or type(thinking) is not bool
                or not isinstance(request['messages'], list)):
            raise ValueError('request differs from registered generation')
        emit({'id': envelope['id'], 'response': completion_body(complete(request))})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--model', required=True)
    profiles = parser.add_mutually_exclusive_group()
    profiles.add_argument('--reasoning', action='store_true',
                        help='opt in to the registered 1024-token reasoning profile')
    profiles.add_argument('--intent-first', action='store_true',
                          help='opt in to the two exact selector/binder generation profiles')
    args = parser.parse_args()
    if not Path(args.model).is_dir():
        raise ValueError('existing local model directory required')
    os.environ['HF_HUB_OFFLINE'] = '1'
    os.environ['TRANSFORMERS_OFFLINE'] = '1'
    # Optional profile only: deterministic tests and other backends need no MLX.
    from mlx_lm import load, stream_generate
    from mlx_lm.sample_utils import make_sampler
    model, tokenizer = load(args.model, trust_remote_code=False)

    def complete(request):
        prompt = tokenizer.apply_chat_template(request['messages'], tokenize=True,
                                              add_generation_prompt=True,
                                              enable_thinking=request['extra_body']['chat_template_kwargs']['enable_thinking'])
        response_format = request['extra_body'].get('response_format')
        processors = ([] if response_format is None else [finite_choice_processor(
            tokenizer, response_format['json_schema']['schema']['enum'], len(prompt),
            request['max_completion_tokens'])])
        pieces, final = [], None
        for response in stream_generate(model, tokenizer, prompt=prompt,
                                        max_tokens=request['max_completion_tokens'],
                                        sampler=make_sampler(temp=0), logits_processors=processors):
            pieces.append(response.text)
            final = response
        if final is None or final.finish_reason not in {'stop', 'length'}:
            raise ValueError('native generation has no terminal reason')
        return {'choices': [{'message': {'content': ''.join(pieces)},
                             'finish_reason': final.finish_reason}],
                'usage': {'prompt_tokens': final.prompt_tokens,
                          'completion_tokens': final.generation_tokens,
                          'total_tokens': final.prompt_tokens + final.generation_tokens},
                'native_metrics': {'prompt_tps': final.prompt_tps,
                                   'generation_tps': final.generation_tps,
                                   'peak_memory': final.peak_memory}}
    serve(sys.stdin, sys.stdout, model=args.model, complete=complete, reasoning=args.reasoning,
          intent_first=args.intent_first)


if __name__ == '__main__':
    main()
