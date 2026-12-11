"""Read-only structural navigation over delivered source items, never eval truth."""
import re

from .reader_protocol import INTERACTIVE_ROLES, PARTIAL_GROUP_HINT, project_sources
from .source_references import validate_scalar_text


POSITION_HINT = re.compile(r"\b(?:aria[-_])?(?:posinset|setsize)\s*[:=]", re.IGNORECASE)


def _matches_role(node, role):
    return role is None or (node['role'] in INTERACTIVE_ROLES if role == 'interactive'
                            else node['role'] == role)

def _attributes(line, node):
    if node['name'] is not None:
        # The projection already parsed the full source name; quoted text is data.
        return line[line.index("'") + len(node['name']) + 2:]
    return line.partition(', ')[2]


def _possibly_matches_scope(line, selector):
    header = re.match(r"^[ \t]*(?:\[\d+\] )?([A-Za-z][A-Za-z0-9]*)(.*)$", line)
    if not header or header[1] != selector['role']:
        return False
    remainder = header[2].lstrip()
    label = "'" + selector['name'] + "'"
    return label.startswith(remainder) or remainder.startswith(label)


def member_traversal(delivered_items, scope):
    """Bind semantic list membership from all observed matching representations.

    A mixed direct/wrapped layout remains list_items, so ordinary navigation's
    agreement/row-completeness checks refuse it rather than dropping a source.
    """
    if scope['role'] != 'list':
        return 'children'
    candidates = []
    for source in project_sources(delivered_items, source_tree=True):
        nodes = source['tree']['nodes']
        for node in nodes:
            if node['name'] == scope['name'] and node['role'] == scope['role']:
                children = [child for child in nodes if child['parent_line'] == node['line']]
                # Inspect both representations before choosing the traversal.
                members = [member for child in children for member in (
                    [n for n in nodes if n['parent_line'] == child['line']]
                    if child['role'] == 'listitem' else [child])]
                candidates.append((children, members))
    groups = [children for children, _ in candidates]
    discriminator = scope.get('contains')
    if not scope['name'] and discriminator is not None:
        identity = lambda n: (n['name'], n['role'])
        wanted = identity(discriminator)
        witnesses = {identity(n) for _, members in candidates
                     if any(identity(n) == wanted for n in members)
                     for n in members if n['name']}
        groups = [children for children, members in candidates
                  if any(identity(n) in witnesses for n in members if n['name'])]
    if groups and not any(child['role'] == 'listitem' for group in groups for child in group):
        return 'children'
    return 'list_items'


def _leading_actions(children, scope, unparsed_lines):
    run = []
    end = scope['closing_line']
    for child in children:
        if child['role'] not in INTERACTIVE_ROLES or not child['name']:
            end = child['line']
            break
        run.append(child)
    closed = bool(run and end is not None and not any(
        run[0]['line'] < gap < end for gap in unparsed_lines))
    return run, closed, end


def region_catalog(delivered_items):
    """Source-only region descriptions; not queries, answers or closure overrides."""
    result = []
    typed = lambda n: {'node_label': n['name'], 'node_role': n['role']}
    for source in project_sources(delivered_items, source_tree=True):
        nodes = source['tree']['nodes']
        by_line = {node['line']: node for node in nodes}
        for parent in nodes:
            children = [n for n in nodes if n['parent_line'] == parent['line']]
            if not children and parent['role'] not in {
                    'list', 'toolbar', 'navigation', 'main', 'group', 'region', 'menu',
                    'listbox', 'tablist', 'tree', 'table', 'grid', 'treegrid', 'dialog',
                    'form', 'radiogroup', 'RootWebArea'}:
                continue
            members = []
            for child in children:
                if child['role'] == 'listitem':
                    members.extend(n for n in nodes if n['parent_line'] == child['line'])
                else:
                    members.append(child)
            named = [n for n in members if n['name']]
            scope = typed(parent)
            if not parent['name']:
                scope = {**scope, 'contains': typed(named[-1]) if named else None, 'bounds': None}
            runs = []
            run, closed, end = _leading_actions(children, parent, source['tree']['unparsed_lines'])
            if closed and not any(PARTIAL_GROUP_HINT.search(
                    _attributes(source['text'].splitlines()[n['line'] - 1], n)) for n in [parent, *run]):
                runs.append({'scope': {**typed(parent), 'contains': typed(run[-1]),
                             'bounds': {'first': typed(run[0]), 'last': typed(run[-1])},
                             'extent':'leading_action_run'}, 'closed_by_line':end})
            ancestors = []
            ancestor = by_line.get(parent['parent_line'])
            while ancestor is not None:
                ancestors.append(typed(ancestor))
                ancestor = by_line.get(ancestor['parent_line'])
            result.append({'ancestor_path': list(reversed(ancestors)),
                           'source_item_index': source['source_item_index'],
                           'parent_line': parent['line'], 'scope': scope,
                           'parent_closed': parent['closing_line'] is not None,
                           'members': [typed(n) for n in members], 'local_action_runs': runs})
    return result


def binding_regions(delivered_items):
    """Finite source-derived scope choices; handles cannot select evidence subsets."""
    import json
    choices = {}
    for observed in region_catalog(delivered_items):
        scopes = [('container', observed['scope'])] + [
            ('leading_action_run', run['scope']) for run in observed['local_action_runs']
            if not observed['scope']['node_label']]
        for kind, scope in scopes:
            encoded = json.dumps(scope, sort_keys=True, ensure_ascii=True).encode()
            key = (kind, encoded)
            choice = choices.setdefault(key, {'kind': kind,
                'scope': scope, 'observations': []})
            choice['observations'].append({'source_item_index': observed['source_item_index'],
                'parent_line': observed['parent_line'], 'parent_closed': observed['parent_closed'],
                'ancestor_path': observed['ancestor_path']})
    return [{**choices[key], 'region_id': key[0] + ':' + str(index)}
            for index, key in enumerate(sorted(choices))]


def navigate(delivered_items, query, *, include_observations=False, anonymous_scopes=False):
    """Evaluate a whole-scope query; missing evidence cannot establish absence."""
    return _navigate(delivered_items, query, include_observations=include_observations,
                     anonymous_scopes=anonymous_scopes)


def navigate_regions(delivered_items, query, *, include_observations=False):
    """Evaluate an explicitly identified observed region, not global absence."""
    scope = query.get('scope') if isinstance(query, dict) else None
    if not isinstance(scope, dict) or set(scope) not in (
            {'name', 'role', 'contains', 'bounds'}, {'name', 'role', 'contains', 'bounds', 'extent'}):
        raise ValueError('explicit region scope required')
    extent = scope.get('extent')
    if 'extent' in scope and (extent != 'leading_action_run' or query.get('traversal') != 'children' or scope['bounds'] is None):
        raise ValueError('leading action run requires child boundaries')
    member = scope['contains']
    if member is not None and not _valid_selector(member):
        raise ValueError('exact observed member required')
    bounds = scope['bounds']
    if bounds is not None and (
            query.get('traversal') != 'children' or not isinstance(bounds, dict)
            or set(bounds) != {'first', 'last'}
            or not all(_valid_selector(boundary) for boundary in bounds.values())):
        raise ValueError('unique exact child bounds required')
    canonical = {**query, 'scope': {'name': scope['name'], 'role': scope['role']}}
    return _navigate(delivered_items, canonical, anonymous_scopes=True, member=member, bounds=bounds,
                     include_observations=include_observations, extent=extent)


def _valid_selector(selector, *, anonymous=False):
    return (isinstance(selector, dict) and set(selector) == {'name', 'role'}
            and isinstance(selector['role'], str) and bool(selector['role'])
            and isinstance(selector['name'], str) and (bool(selector['name']) or anonymous))


def _scope_members(nodes, scope, traversal_kind):
    children = [n for n in nodes if n['parent_line'] == scope['line']]
    traversal = children
    rows_complete = True
    if traversal_kind == 'descendants':
        descendant_lines = {scope['line']}
        traversal = []
        for node in nodes:
            if node['parent_line'] in descendant_lines:
                descendant_lines.add(node['line'])
                traversal.append(node)
    member_nodes = traversal
    if traversal_kind == 'list_items':
        traversal, member_nodes = [], []
        for row in children:
            row_children = [n for n in nodes if n['parent_line'] == row['line']]
            # A malformed row must not hide an observed action that
            # identifies an unresolved matching region.
            member_nodes.extend(n for n in [row, *row_children]
                                if n['role'] in INTERACTIVE_ROLES)
            if (row['role'] != 'listitem' or len(row_children) != 1
                    or row_children[0]['role'] not in INTERACTIVE_ROLES):
                rows_complete = False
                continue
            traversal.append(row_children[0])
    return traversal, member_nodes, rows_complete, children


def _navigate(delivered_items, query, *, include_observations=False,
              anonymous_scopes=False, member=None, bounds=None, extent=None):
    if (not isinstance(query, dict)
            or set(query) != {'operation', 'scope', 'traversal', 'role', 'anchor', 'relation'}
            or query['operation'] not in ('successor', 'enumerate', 'count', 'between')
            or query['traversal'] not in ('children', 'descendants', 'list_items')
            or (query['role'] is not None and (not isinstance(query['role'], str) or not query['role']))):
        raise ValueError('unsupported navigation query')
    if query['operation'] == 'successor':
        if query['relation'] not in ('immediate', 'next_matching'):
            raise ValueError('unsupported successor relation')
        selectors = (query['scope'], query['anchor'])
    elif query['operation'] == 'between':
        if (query['relation'] is not None or not isinstance(query['anchor'], dict)
                or set(query['anchor']) != {'first', 'last'}):
            raise ValueError('between requires two ordered boundaries')
        selectors = (query['scope'], query['anchor']['first'], query['anchor']['last'])
    else:
        if query['anchor'] is not None or query['relation'] is not None:
            raise ValueError('enumeration has no anchor or successor relation')
        selectors = (query['scope'],)
    for index, selector in enumerate(selectors):
        if not _valid_selector(selector, anonymous=anonymous_scopes and index == 0):
            raise ValueError('exact source name and role required')
    if query['traversal'] == 'list_items' and query['scope']['role'] != 'list':
        raise ValueError('list-item traversal requires a list scope')
    outcomes, indices, unassociated = [], [], []
    sources = project_sources(delivered_items, source_tree=True)
    validate_scalar_text(sources)
    # Anonymous scope identity needs positive observed evidence, not merely a role.
    # Seeds come only from actually identified scopes; never from partial candidates.
    witnesses = set()
    if member is not None and not query['scope']['name']:
        for observed in sources:
            for parent in observed['tree']['nodes']:
                if parent['name'] == query['scope']['name'] and parent['role'] == query['scope']['role']:
                    _, members, _, _ = _scope_members(observed['tree']['nodes'], parent, query['traversal'])
                    if any(n['name'] == member['name'] and n['role'] == member['role'] for n in members):
                        witnesses.update((n['name'], n['role']) for n in members if n['name'])
        references = ([query['anchor']] if query['operation'] == 'successor' else
                      list(query['anchor'].values()) if query['operation'] == 'between' else [])
        references += list(bounds.values()) if bounds else []
        witnesses.update((n['name'], n['role']) for n in references if n['name'])
    for source in sources:
        nodes = source['tree']['nodes']
        lines = source['text'].splitlines()
        header_associated = (bool(query['scope']['name']) or member is None or any(
            (n['name'], n['role']) in witnesses for n in nodes if n['name']))
        matching_headers = [number for number in source['tree']['unparsed_lines']
                            if _possibly_matches_scope(lines[number - 1], query['scope'])]
        if not header_associated:
            unassociated.extend({'source_item_index':source['source_item_index'], 'scope_line':number,
                                 'reason':'no_positive_anonymous_identity'} for number in matching_headers)
        if header_associated and matching_headers:
            outcomes.append(('unknown', ()))
            indices.append(source['source_item_index'])
        for scope in nodes:
            if scope['name'] != query['scope']['name'] or scope['role'] != query['scope']['role']:
                continue
            traversal, member_nodes, rows_complete, children = _scope_members(nodes, scope, query['traversal'])
            extent_closed = False
            if extent == 'leading_action_run':
                traversal, extent_closed, _ = _leading_actions(children, scope, source['tree']['unparsed_lines'])
                member_nodes = traversal
                extent_closed = extent_closed and not any(
                    PARTIAL_GROUP_HINT.search(_attributes(lines[n['line'] - 1], n))
                    for n in [scope, *traversal])
                # A maximal observed leading run is selected by its actual endpoints.
                if extent_closed and (not traversal or any(
                        endpoint['name'] != node['name'] or endpoint['role'] != node['role']
                        for endpoint, node in ((bounds['first'], traversal[0]), (bounds['last'], traversal[-1])))):
                    if include_observations:
                        unassociated.append({'source_item_index':source['source_item_index'],
                                             'scope_line':scope['line'], 'reason':'leading_extent_does_not_match'})
                    continue
            if member is not None and not any(
                    n['name'] == member['name'] and n['role'] == member['role'] for n in member_nodes):
                # Incomplete observations cannot disprove membership of unseen content.
                associated = (bool(scope['name']) or any(
                    (n['name'], n['role']) in witnesses for n in member_nodes if n['name']))
                incomplete = ((not extent_closed if extent else scope['closing_line'] is None) or not rows_complete
                              or any(PARTIAL_GROUP_HINT.search(_attributes(lines[n['line'] - 1], n))
                                     for n in [scope, *member_nodes]))
                if associated and incomplete:
                    indices.append(source['source_item_index'])
                    outcomes.append(('unknown', ()))
                elif incomplete:
                    unassociated.append({'source_item_index':source['source_item_index'],
                                         'scope_line':scope['line'],
                                         'reason':'no_positive_anonymous_identity'})
                continue
            indices.append(source['source_item_index'])
            bounded = False
            if bounds is not None:
                positions = [[i for i, node in enumerate(traversal)
                              if node['name'] == boundary['name'] and node['role'] == boundary['role']]
                             for boundary in (bounds['first'], bounds['last'])]
                if (any(len(matches) != 1 for matches in positions)
                        or positions[0][0] > positions[1][0]):
                    outcomes.append(('unknown', ()))
                    continue
                traversal = traversal[positions[0][0]:positions[1][0] + 1]
                bounded = True
            peers = [n for n in traversal if _matches_role(n, query['role'])]
            relevant = [scope]
            if bounded:
                relevant += traversal
            elif query['traversal'] == 'descendants':
                relevant += traversal
            elif query['traversal'] == 'list_items':
                relevant += [*children, *traversal]
            complete = ((extent_closed if extent else scope['closing_line'] is not None or bounded) and rows_complete
                        and not any(PARTIAL_GROUP_HINT.search(_attributes(lines[n['line'] - 1], n)) for n in relevant))
            if bounded and any(traversal[0]['line'] < line < traversal[-1]['line']
                               for line in source['tree']['unparsed_lines']):
                complete = False
            if query['traversal'] == 'children' and any(
                    POSITION_HINT.search(_attributes(lines[n['line'] - 1], n)) for n in children):
                complete = False
            sibling_indents = {}
            for node in [*children, *traversal]:
                sibling_indents.setdefault(node['parent_line'], set()).add(
                    re.match(r'[ \t]*', lines[node['line'] - 1])[0])
            if any(len(indents) > 1 for indents in sibling_indents.values()):
                complete = False
            if not complete:
                outcomes.append(('unknown', ()))
                continue
            if query['operation'] in ('enumerate', 'count'):
                values = ((str(len(peers)),) if query['operation'] == 'count'
                          else tuple(n['name'] for n in peers))
                outcomes.append(('known', values)
                                if query['operation'] == 'count' or all(n['name'] is not None for n in peers)
                                else ('unknown', ()))
                continue
            if query['operation'] == 'between':
                first, last = query['anchor']['first'], query['anchor']['last']
                starts = [i for i, n in enumerate(traversal)
                          if n['name'] == first['name'] and n['role'] == first['role']]
                ends = [i for i, n in enumerate(traversal)
                        if n['name'] == last['name'] and n['role'] == last['role']]
                if not starts or not ends or any(a >= b for a in starts for b in ends):
                    outcomes.append(('unknown', ()))
                else:
                    for a in starts:
                        for b in ends:
                            inside = [n for n in traversal[a + 1:b]
                                      if _matches_role(n, query['role'])]
                            outcomes.append(('known', tuple(n['name'] for n in inside))
                                            if all(n['name'] is not None for n in inside)
                                            else ('unknown', ()))
                continue
            if not any(n['name'] == query['anchor']['name'] and n['role'] == query['anchor']['role']
                       for n in traversal):
                outcomes.append(('unknown', ()))
            for index, node in enumerate(traversal):
                if node['name'] != query['anchor']['name'] or node['role'] != query['anchor']['role']:
                    continue
                remaining = traversal[index + 1:]
                if query['relation'] == 'next_matching':
                    remaining = [n for n in remaining if _matches_role(n, query['role'])]
                if not remaining:
                    outcomes.append(('absent', ()))
                elif (remaining[0]['name'] is None
                      or not _matches_role(remaining[0], query['role'])):
                    outcomes.append(('unknown', ()))
                else:
                    outcomes.append(('known', (remaining[0]['name'],)))
    state, values = outcomes[0] if outcomes and len(set(outcomes)) == 1 else ('unknown', ())
    result = {'state': state, 'values': list(values), 'source_item_indices': sorted(set(indices))}
    if include_observations:
        result['unassociated_observations'] = unassociated
        result['observations'] = [{'state': s, 'values': list(v)} for s, v in outcomes]
    return result
