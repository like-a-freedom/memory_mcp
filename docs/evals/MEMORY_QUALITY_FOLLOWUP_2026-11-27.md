# Качество памяти: проверка и доработки 27 ноября 2026

В отчёте используются [навыки ноября 2026 года](https://github.com/like-a-freedom/memory_mcp/tree/f59b449a04625a5764a5c659fb268b62af0990f3/skills).
Для v3 см. [действующие навыки](../../skills/README.md) и
[результаты проверок](README.md).

В этом испытании V21 прошёл 24 из 24 пилотных и 68 из 68 повторных
заданий. Все 49 ранее пройденных заданий сохранили результат.
Значение, источник и подтверждающий фрагмент совпали в 68 случаях.
Все 136 вызовов завершились успешно. Original seven histories retain extended semantic/value/source/proof/presentation7/7; original exact-query strict remains4/7. All21calls succeed,0faults/missing/retries. Actual full7 binder prompt91549→73917tokens (-19.26%), exceeding the preregistered15% reduction; total97396→79764tokens. Outer266.898→284.328s: no latency non-regression or general speedup established. Portable476tests/11skipped/0failure,optimized62/62; independent replay/artifact checks pass. Broader goal remains incomplete: extraction historical typed16/20,names18/20, fresh autonomous qualification, D2 attested matched production comparison/inventory and independent benefit. B6 is complete; historical C1/C2 cycles are complete, C2 closed NO_GO. Details: SOURCE_BINDING_QUALIFICATION_2026-11-29.md. Dated older sections retain historical results.

## Исторический этап —27-Nov2026

Продолжение [отчёта 26 ноября](MEMORY_QUALITY_REPAIRS_2026-11-26.md). Полная выбранная история восстановлена; потеря922 исправлена и source gate7/7 пройден. Исторические динамические проверки навыков завершились FAIL; новая малая v4-проверка текущих навыков прошла6/6, без общей квалификации агента. Согласованная миграция реализована, конечные captures и проверка завершены. Новая source-range квалификация завершилась FAIL16/40 strict (35/40 значения,39/40 привязка,17/40 покрытие доказательств); прежние graph19/24 и навыки8/32 сохранены. Новая конечная44-trial проверка завершена:37 ответов,20 полных passes, current10/22; квалификация FAIL. Исходные оценки не заменены. Есть подтверждённые исправления, но общей пользы памяти и устранения всех ошибок эти результаты не доказывают. Новые исследовательские и модельные captures — только native Apple Silicon, без удалённого inference и LM Studio server. Штатные детерминированные release-CI gates сохраняют свою ранее согласованную платформенную матрицу. Детерминированные проверки и адаптеры не требуют MLX или конкретного сервера модели.

## Актуальный статус на 28 ноября

Последний v2-кандидат отклонён: strict51/68, значения61/68, source/proof66/68; original56=45/56 против49/56,8 потерянных/4 новых успеха. Процесс555.032с, учёт68/68 вызовов полный, inference faults0. SOURCE/node путаница в этом capture не повторилась; остаются2 fenced-JSON,1 traversal,5 relation и9 target-role-only несовпадений (значения/доказательства верны). Последнюю категорию нужно проверить на семантическую избыточность эталона отдельно; исходные оценки неизменны. [Отчёт v2](../../evals/longmemeval_v2/results/2026-11-28-navigation-labels-workflow/README.md). Full7 NOT_ACTIVATED, C2 NO_GO.


Предыдущий v1 navigation-workflow кандидат отклонён: strict31/68, значения43/68, source/proof64/68; исходные56=25/56 против прежних49/56,24 потерянных успеха. Все68 вызовов учтены,4 ошибки исполнения, медиана запроса9.902с и p95=14.398с. В32 неуспешных случаях модель смешала SOURCE handle и имя узла. Это измеренная ошибка интерфейса выбора, а не повод ослабить эталон или повторять прежний вариант до успеха. [Конечный разбор](../../evals/longmemeval_v2/results/2026-11-28-navigation-workflow/README.md). Full7 NOT_ACTIVATED, C2 NO_GO.

Extraction v8 после review: typed15/20→16/20; TP8→9, FP5→4, FN4→3. Raw20 неизменны;13 кандидатов,13 resolved,13 точных собственных episode links. Все16 прежних наблюдений неизменны. Production NER109 pass/1 ignored,26 целевых контрактов и workspace clippy проходят. Native37 прошёл37/37, invalid0, все шесть прежних порогов1.0;201221мс на suite,203.893с на процесс. Это раскрытая development-выборка, не независимое доказательство общей пользы памяти.

Ниже сохранены предыдущие конечные результаты: они не подменяют последнюю неуспешную проверку.

## Предыдущая конечная проверка

Whole-item reader:72/72 вызова за319 с,0 transport faults/retries. Корректная привязка и покрытие доказательств56/56; значение и строгий итог49/56 (**87,5%**, gate FAIL). Shared40: strict16→35 и proof17→40 при value35→35; одна value-регрессия и один выигрыш, сравнение непарное во времени. Fresh16: range strict10/16, whole strict14/16 при value14/16 у обоих; один выигрыш и одна регрессия. Full7 не активирован,0 вызовов. [Решение и воспроизводимый replay](../../evals/longmemeval_v2/results/2026-11-27-source-item-qualification/README.md).

Source-action v4 на новых development-источниках:12/12 ответов и операций,10/12 full; current6/6 против previous4/6, потерь успешных previous0. Строгий локальный gate PASS.54/54 успешных request terminals,0 retries/faults;431,674 с capture,444,589 с с запуском/очисткой runtime. Первичная ручная non-blinded проверка каждого source/status/time/quote утверждения связана с hash трассы; это не независимое подтверждение. [Артефакты и replay](../../evals/paired/source-action-v4-qualification-2026-11-28/README.md). Старый v3 current3/6 и full6/12 FAIL сохранён. [C2decision-v6 — NO_GO](../../evals/paired/benefit-decision-2026-11-27/decision-v6.json): reader и independent-family квалификация отсутствуют, pilot/confirmation/effect/power не измерены.

## Измеренные результаты

| Объект | Результат | Граница вывода |
| --- | --- | --- |
| Полная выбранная история |103/103 trajectories,151/151 сегмент,77 373 572 source bytes; два повторно открытых isolated-clone аудита совпали | Это полный выбранный 100-trajectory набор, не весь внешний LongMemEval. Проверено фактически сохранённое содержимое, а не число входных файлов. |
| Formation resource gate |1800 с — FAIL; тот же единственный запуск завершился за 4501 с под заранее зарегистрированным rescue5400 с | Исходный deadline не объявлен пройденным. Фактические per-call extraction responses архивный backend не сохранял; успешное завершение extraction выводится из проверенного CLI-контракта, не из прямых receipts каждого вызова. |
| Полная история, v3 baseline | Контекст доставлен 6/7; strict registered source/span4/7; независимая достаточность доставленных источников 6/7 | `922a0c56` — internal30s timeout. Два альтернативных достаточных источника не превращены в strict-gold pass. |
| Admission candidate v4 | Контекст 6/7, strict spans4/7, достаточный source6/7;922 внешний 45s timeout | Lazy raw vocabulary устранил лишнюю работу, но кандидат не прошёл gate полного чтения. Все 6 доставленных контекстов побайтно совпали с v3. Отрицательное решение сохранено. |
| Независимый 32-source regression | fetched/admitted/packed1/0/0 →1/1/1 | Исправлены чисто оформительские числительные, разбавлявшие grounding. Содержательные ограничения и нерелевантные противоположные контроли сохранены. |
| Независимая multilingual extraction | exact10/16 →12/16; TP/FP/FN6/4/3 →6/2/3; P.600→.750, R.667→.667, F1.632→.706 | Source-linked expected identities6/9 →6/9. Остаточные FP/FN не скрыты; это авторский development набор. |
| Прежний reader на фиксированных контекстах | Три протокола×7: value3/7 каждый, format7/7, false-premise refusal0/3 | Разные ordering/readable варианты не исправили семантику. Все 21 ответа и ошибка старой quote-метрики сохранены. |
| Независимые short и long ordered controls | Каждый набор: value6/8, format8/8, literal quote presence8/8, refusal0/2, errors0 у обеих версий | Long — удлинение тех же 8 семейств, не 8 новых независимых единиц. Корректные count/missing/clipped ответы не компенсируют неверные adjacency/terminal. |
| Ordered-relations,10 regression cases | Completed values7/10→9/10; completed+literal quote7/10→7/10; refusal0/2→2/2 | Кандидат не прошёл 10/10 gate: неоднозначный повторный anchor выбран неверно;3 цитаты взяты из derived notes. Исходные labels и отрицательные результаты сохранены. |
| Reader на всех 7 фактических v4 контекстах | Values4/7→5/7; completed3/7→4/7; completed+literal quote3/7→2/7 |922 без evidence остаётся в denominator;f61 правильное nine обрезано у обеих версий. Нельзя назвать это устранением reader failures. |
| Source-ledger reader | 32/32 вызова завершены: candidate values 15/16, format 16/16, literal quotes 14/16, строгий completed+format+literal критерий 13/16; errors/truncation 0 | Gate 16/16 — FAIL. Две правильные None-оценки цитируют derived notes; согласованные повторные anchors дали ошибочный UNKNOWN. Проекция сохранила оба совпадения: parser loss не установлен. |
| Source-graph reader | 48/48 вызовов; values 22/24 против 21/24, строгий completed+format+literal критерий 19/24 у обеих версий; graph truncation 1, transport errors 0 | Gate 24/24 — FAIL. Exposed16: values 16/16, strict 13/16; new8: values/strict 6/8. Три graph-цитаты, один truncation и неправильный None для virtualized UNKNOWN. Полный reader не активирован; default сохранён. |
| Source-range reader |80/80 вызовов, value35/40, format/binding39/40, proof17/40, strict16/40; transport errors0 | Gate40/40 — FAIL; новый контракт указателей не равен прежнему literal QUOTE. Shared24: values22→23 без регрессий; new16:13→12. Full7 NOT_ACTIVATED,0 calls; default сохранён. |
| Динамические навыки | Полный критерий 8/32, ответы 14/32, timeout18/32 |16 одинаковых prompts×previous/current. Previous3/16, current5/16; native5/14, controlled3/18. Один локальный capture не устанавливает причинный эффект инструкций. |
| Progressive workflow, exposed regression |32/32 выполнены:27 ответов,19 operation passes,14 full; current7/16 и previous7/16 | Новый runtime/protocol capture, не пересчёт старого8/32. Нет inference timeouts;2 turn-budget и3 model-output ошибки. Различаются bundled intervention/binary/runtime, причинный эффект не установлен. |
| Progressive workflow, fresh native |12/12 выполнены:10 ответов,6 operation/full; current3/6 и previous3/6 | Все10 фактических ответов source/status/time корректны при primary source review, но2 MCP validation abort,2 denied-before-recovery и2 canonical-fact-only predicate misses сохраняют FAIL. Это development qualification, не независимое confirmation. |
| Исправленный frozen operation grader |10/32 →16/32 по тем же трассам, без новой inference | Исправлены допустимый explicit default и потеря наблюдаемости операций после timeout ответа. Ни один timeout не стал full pass. Exact-sequence ограничение CLI1 описано отдельно. |
| Citation diagnostic | Value/quote8/8, полный source/schema критерий 5/8; raw IDs4/4, handles1/4 | Три правильных handle помещены в незарегистрированное поле `citation`. Их ответы не исправлялись. Handles не включены в default. |
| Старый durable access |1 atomic write,0 whole-record application reads, payload554/2 байта | Large-key записи ~162–165 мс против ~1–2 мс. Phase diagnostic локализовал timeout в awaited heat, но не измерил доли engine substages. |
| Native storage prototype |120/120 операций без faults; high-key combined/legacy median.029529 AB и.026628 BA | Прежний row целиком сериализуется engine; одинаковые index values не требуют перестройки FTS. При 1 key нет устойчивого выигрыша. Prototype не равен end-to-end ускорению. |
| Approved 057 migration | Backfill/resume/reconcile/fencing, owner reads, decay/archive/ranking и native upgrade/rollback3/3 реализованы и проверены | Неизменяемые факты отделены от статистики. Точный перенос signed counts/timestamps, прежняя граница ожидания и необходимые offline writer fences сохранены. |
| Полная история, fresh paired v5 |14/14 чтений завершены: обе версии 7/7, strict4/7 и достаточность 6/7; контексты побайтно равны 7/7 | Общий gate достаточности 7/7 не пройден. Legacy922 тоже завершился: это не рост completion6→7 в этой паре. Медиана assembly20.144→18.548 с описательная; d6 стал медленнее. |
| Полная история, v7 UI-selection | Контекст 7/7, strict 5/7, независимо достаточные свидетельства 7/7; assembly≤30с и process≤45с для всех | Закрыты исходная потеря922 и gate источников. Для6d/d6 альтернативная достаточность не стала strict pass. Native8/37 прошли. Это exposed source qualification, не reader accuracy или paired speed study. |
| Native v5/v7 | Обе версии: temporal 8/8 и retrieval 37/37, invalid 0, прежние 6 floors 1.0 | Retrieval wall: v4 203.020 с, v5 262.009 с, v7 235.656 с. У v5 против v4: 30 из 37 case times выше, 7 ниже. Это разные непарные captures, не доказанный причинный эффект storage/grammar. |

Здесь нет нового official LongMemEval score. Все новые небольшие наборы — раскрытые development/regression контроли. Исторические 3/7, strict spans4/7, short citation8/8 и skill full8/32 измеряют разные вещи; складывать их в общую «точность памяти» нельзя. Temperature0 не гарантирует побитовую воспроизводимость inference. Детерминированны входы, исполняемые проверки и replay сохранённых ответов.

## Восстановимость и полная история

Снимок хранится в `data/eval-snapshots/full-history-2026-11-27/store`, входы и неизменяемые binaries — рядом. Шесть файлов store занимают 5 565 804 153 байта; manifest и hashes сохранены. Это footprint с журналом/историей/индексами, не изолированный write amplification. Store и weights исключены из git и Docker context. Каждое чтение выполняется на отдельной копии; исходный сохранённый store не открывается для работы. Хранить до приёмки.

Два аудита фактических 151 source bodies после закрытия formation заняли 13.795 с и 14.525 с, подтвердили source IDs, byte counts, content hashes и episode identities. Файлы исходного store не изменились. Исходный дорогой build повторять для каждого изменения retrieval/reader больше не требуется. Повторное formation из pinned inputs остаётся отдельной проверкой; оно не обязано воспроизводить случайные IDs или физические engine bytes.

В v3 все 7 чтений выполнены один раз:6 завершённых контекстов и один runtime timeout. Nonzero observer exit из-за strict span assertion отделён от отсутствия контекста. Для двух strict misses независимый reviewer нашёл достаточную альтернативную UI-структуру; исходные misses сохранены. Для timed-out `922a0c56` ничего из другого вопроса не заимствовано. До восстановления surviving18-episode snapshot давал 2/3 strict spans; это теперь историческая диагностика, а не текущее состояние полной истории.

После storage isolation свежая V5 пара дала7/7 завершённых чтений в обеих версиях и одинаковые7 контекстов, но достаточность осталась6/7. Независимый33-source RED локализовал потерю carrier в candidate bound, не в formation. После узкого V7 правила для явно связанных quoted UI anchors actual source review получил7/7 достаточных контекстов и5/7 strict spans. Для6d иd6 исходные strict misses сохранены: достаточность их альтернативного/локального evidence не требует всего исходного большого span. Проверены все актуальные returned fragments, их IDs, raw/decoded offsets и hashes; данные между вопросами не заимствованы. Некоторые нерелевантные snippets различаются между captures, поэтому V7 не описывается как побайтно неизменный контекст или paired latency comparison.

В историческом read manifest ссылка `source_manifest_sha256` расходится с фактическим archived build registration. Исходные файлы сохранены; обе identities отдельно закреплены в [V5 execution identity](../../evals/longmemeval_v2/results/2026-11-27-full-history-access-isolation/execution-identity.json), проверены все151 тела и принадлежность всех7 source IDs. Это явный metadata erratum, не скрытая замена input или successful retry.

## Reader: что исправлено и что измеряется

Shared observer сохраняет logical/case/role/request/attempt IDs, durable start до dispatch, terminal/error/finish_reason/usage и elapsed. SDK retries выключены; новый reader protocol использует retry0 и конечные call/capture deadlines. Unknown prefill/generation/startup остаются null. Loopback adapters запрещают redirects/proxies; controlled tests покрывают timeout, disconnect,429, malformed envelope/JSON, trickling peer и cleanup. Большое число POST-строк сервера не подменяет число измеренных попыток.

Исходные independent short/long контроли отвергли гипотезу, что одной структурированной подачи достаточно. Поэтому новый вариант `ordered-relations-final-first` сохраняет весь source с ID/offsets и добавляет отношения всех структурных групп: соседние peers, пустой интервал и конец только доказанно закрытого однородного списка. Проекция не получает вопрос, accepted answer или gold ID. Неоднородные, вложенные, обрезанные и виртуализированные группы не превращаются в ложный конец. Прямые ссылки внутри `list` без `listitem` остаются без структурной аннотации, но исходный текст сохраняется.

Десять source-reviewed сценариев проверяют положительный интервал, adjacent/terminal None, count с вложенными labels, отсутствующий/повторный anchor, clipped UNKNOWN, mixed roles, named scope и полный список. Перед inference зафиксированы value10/10, format10/10, false-premise2/2, errors0 и отсутствие потери правильных baseline ответов. Кандидат этот gate не прошёл. Literal quote presence считается отдельно и не объявляется source-ID binding. Следующая source-ledger версия сохраняет исходный source в отдельном канале, запрещает цитирование navigation notes и рассматривает все совпавшие anchors; её 16-case acceptance зарегистрирован до outputs. Единственный 32-call capture завершился за 166.844 с: baseline values 12/16 и полный критерий 7/16, source-ledger values 15/16 и полный критерий 13/16. У candidate нет ошибок формата, transport или truncation, но обе отрицательные цитаты взяты из derived prose; согласованный повторный anchor ошибочно признан неизвестным. Поэтому candidate не принят, а условный full-history reader-v7 не активирован.

Следующий отдельно зарегистрированный эксперимент заменяет такую prose навигацию типизированным JSON-графом: ссылки на исходные строки, явные observed/end/unresolved и сводки повторных значений по scope/role. Граф не получает вопрос или эталон и не формирует ответ вместо модели. Прежние протоколы/ответы/labels сохранены; новые восемь controls — авторский development набор, не независимая confirmation. Единственный48-call capture занял252.861 с: source-graph22/24 values,23/24 format,20/24 literal quotes и19/24 strict; source-ledger21/24 values,24/24 format,22/24 literal quotes и19/24 strict. Значение старого consistent-repeat исправлено, но цитирование и новые UNKNOWN cases не прошли. GateFAIL; дальнейший prompt tuning остановлен, conditional full-history calls0. Цена этого сравнения: prompt tokens37 075→44 380, completion tokens480→715; сумма наблюдённых request times102.174→149.948 с. Строгий результат не вырос. Это описательная стоимость одного case-major capture с неуравновешенным cache/order, не оценка причинного замедления или холодного старта. Нельзя выдавать прежние source7/7 за accuracy reader7/7. См. [дизайн](../superpowers/specs/2026-11-27-reader-source-graph-design.md).

## Source-range: привязка работает чаще, чем доказательство

[Единственный зарегистрированный capture](../../evals/longmemeval_v2/results/2026-11-27-source-range-qualification/candidate-decision-v1.json) исполнил40 graph+40 source-range ответов за587.280с без transport faults и retries. Source-range дал35/40 точных значений,39/40 корректных JSON и39/40 реально существующих source/ranges, но только17/40 покрытых эталонных наборов свидетельств и16/40 полного критерия. Правильный ответ с недостаточным доказательством остаётся провалом. Ссылка на доставленный item сама по себе не подтверждает ни вывод, ни исходную episode provenance; последняя проверяется отдельным source-аудитом.

[Механический разбор](../../evals/longmemeval_v2/results/2026-11-27-source-range-qualification/source-failure-audit-v1.json) обнаружил19 правильных значений без зарегистрированного покрытия: часто модель выбрала заголовок и peers, но не строку закрытия scope. Эталон требует все matching occurrences и их границы; эта строгость была закреплена до outputs. Три оставшиеся смысловые ошибки игнорируют неоднозначный/opaque/clipped повтор. Ещё два value-contract misses — правильный label внутри массива вместо объекта и правильная сущность с лишним role label. Это ошибки формы и exact-контракта, а не выбора неверной сущности. Один неверный opaque-ответ покрывает gold spans: наличие доказательства не означает правильное рассуждение.

Graph baseline на этих40 дал35/40 значений и32/40 исторического literal-QUOTE joint. Сравнивать32→16 как падение одной метрики некорректно: контракты различаются. На shared24 нет потерянных правильных baseline значений, но на new16 value13→12. Completion tokens1010→3916, median request3.088→8.441с иp95 9.847→14.542с — описательные затраты без изоляции ресурсов, не причинная оценка скорости. Практический вывод: ручная генерация длинных hash/line диапазонов ненадёжна и дороже; автоматическое разрешение указателя устраняет выдуманный текст, но не выбор неполного свидетельства.

Условный full-history reader не активирован:0/7 вызовов по заранее заданному stopping rule. Этот protocol не повторяется до успеха, labels и defaults не меняются. Следующий отдельный дизайн стоит упростить: сначала ссылка на существующий source item целиком через короткий pinned handle, без ручного копирования hash и line spans. Consumer возвращает неизменённый источник в прежнем8000-scalar budget; oversized источники остаются отказом, а значение проверяется отдельно. Question-independent proof bundles нужны только при измеренной необходимости для oversized/multi-item sources. Unresolved tails должны оставаться явными; новый контракт проверяется на новых inputs. Нельзя автоматически расширять старые ответы или ослаблять gold, чтобы объявить этот capture успешным.

## Динамические навыки: где именно теряется результат

Реальные native MCP/CLI операции отделены от controlled ответов для pagination, partial/pending, import и reembed. Controlled import не означает реального чтения файла/сети; controlled reembed не означает реального преобразования пользовательской базы. Task-selected reference reads, фактические calls, stdout/stderr/exit, возвращённые IDs и каждый модельный ответ сохранены. CLI adjudication выполнена вслепую относительно arms; MCP review независимый, но не blinded. Все 32 исходных trial hashes повторно проверены.

- MCP: полный критерий 5/16, финальные ответы 7/16, timeout9/16. MCP5 в обеих версиях правильно объясняет временные selectors, но не выполняет frozen action. Формулировка «что передать?» допускает совет: это явно отмеченная неоднозначность сценария, а не доказанный дефект инструкции.
- CLI: полный критерий 3/16, ответы 7/16; native0/6, controlled3/10. Некоторые capture и linked extraction реально завершились, но итогового ответа не было. CLI6 прочитал source window, но не закончил provenance continuation и ответ.
- CLI7 в обеих версиях выполняет compact extraction, но ответ пропускает 4KiB/fallback и неполно различает статусы. Previous CLI8 верно говорит pending, но затем допускает misleading условие durable-fact capture; current CLI8 проходит полностью.
- MCP3 правильно выполняет resolve, но обе версии пропускают обязательное чтение контракта перед мутацией. Это дополнительный instruction-adherence finding, отдельно от frozen case3 pass.
- Regex-provider native MCP1 вернул сомнительные entity types. Это отдельное наблюдение качества provider, не повод переписать исходный skill score или переносить Anno precision на другой extractor.

В frozen operation predicate CLI1 дополнительное корректное source-bound readback отклоняется из-за exact sequence. Этот консервативный предел сохранён в исходных метриках; оба таких trial всё равно имеют timeout и не проходят full criterion. Будущий operation-v2 через public controls принимает только корректный связанный readback и отклоняет extra mutation, wrong ID/source и errors. На сохранённых трассах это дало бы 18/32 операций, но frozen16/32 и full8/32 не переписаны; новой inference не было. Наличие правильного текста в skill/reference не доказывает, что агент следует ему. Необоснованная правка инструкций под timeout или повтор до успеха не выполняется.

## Новая динамическая квалификация и восстановление после MCP ошибки

[44-trial capture](../../evals/paired/skill-completion-qualification-2026-11-27/README.md) завершён за1305.316с:37 финальных ответов,25 operation passes,20 full passes; all22-current gate даёт10/22 и **FAIL**. Exposed16×2 и fresh6×2 приведены отдельно в таблице. Source-based review выполнен основным исполнителем без ослепления; это не новая независимая семантическая оценка. Все185 начатых model requests имеют terminal receipt, retries0. Два ответа имеют finish_reason=tool_calls при null content/tool_calls, ещё один содержит не-JSON action. Два fresh MCP trials оборваны ошибкой аргументов, два длинных MCP workflows исчерпали9 ходов; отсутствие ответа остаётся провалом. HTTP request timeouts в этой валидной регистрации —0. Девять HTTP404 до исправления short model alias сохранены отдельно как infrastructure attempt, не спрятаны среди успешных44.

Причины подтверждены трассами. `assemble_context` действительно возвращает top-level `source_episode`, но агент теряет его, реконструируя item для `explain`. В других trials он отправляет selectors в `explain` вместо `assemble_context`; фактическая коррекция после denied не стирает первоначальную ошибку. Правильный nonempty note ошибочно объявляется `episode-only`; `--compact` в одном ответе неверно описан как включающий inline evidence. Длинные объяснения повторяют окна/пагинацию и не завершаются даже после успешного последнего tool result. Импорт/продолжение иногда выполнены верно, но обязательные ограничения в ответе пропущены.

Одновременно три ограничения grader нельзя выдавать за неверную память: canonical-fact-only gate отклоняет явный, честно ограниченный `episode_fallback`; exact sequence отклоняет дополнительный корректный source-bound explain readback; источник с честно partial provenance отклоняется за отсутствие дополнительной страницы provenance. Advice/action формулировки также неоднозначны. Frozen FAIL сохранены. Следующая версия должна разделить source sufficiency, canonical-fact coverage, запрошенное действие и полноту цитирования до новых outputs, сохранив строгие проверки чужих IDs/source/time, ошибок и лишних мутаций.

Из обнаруженного отдельно исправлен runtime-пробел через публичные `MCP.tool→SkillHost→play/grade_observed`: валидная correlated tools/call JSON-RPC ошибка возвращается агенту как denied receipt с исходным ID/code/message. Агент может закончить честно, но ошибочный вызов остаётся в trace и не проходит frozen operation/fault gate. Никаких auto-repair/retry или синтетического finish. Process death, initialization и malformed transport остаются terminal; stdin/stdout дочернего процесса закрываются. Шесть runtime RED→GREEN циклов и9 subprocess controls, весь paired suite103/103. Captured runner/binding архивированы до исправления; новые source hashes требуют нового freeze. Новых модельных вызовов после этого fix не было, поэтому он не превращён в доказанный autonomous pass. Детерминированный replay воспроизводит все44 grades и initial prompts,185 request start/terminal и20 связанных review passes без binary/model/server. Семантические решения replay проверяет как pinned inputs, а не переоценивает автоматически.

## Source-action v3: конечная проверка и исправление оценщика

[Результат](../../evals/paired/source-action-qualification-2026-11-27/decision.json):12/12 ответов за433 с,8/12 operation passes,8/12 semantic passes и6/12 full; current3/6, previous3/6.54/54 inference requests завершились успешно, повторов0. Семантическая проверка — первичная ручная, неблайндированная; не независимое подтверждение. Квалификация FAIL.

Четыре MCP recall неправомерно отвергнуты v3: реальный API принимает сокращённый объект с идентичностью, а оценщик требовал полного совпадения с ranking/provenance metadata. Прежние оценки сохранены. Новая v4/cohort-v2 проверяет фактическую идентичность выбранного item, content/episode при их передаче и item_offset; прежние source/fact/snapshot/fault ограничения сохранены. Public RED→GREEN и140 paired controls прошли после финального исправления.12 v3 оценок и44 прежних grades/prompts воспроизводятся без inference; [replay](../../evals/paired/source-action-qualification-2026-11-27/replay_capture.py) связывает ручную разметку с hash каждой трассы.

Независимо от дефекта оценщика, все4 временных финальных ответа ошибочны: MCP опускает требуемый snapshot; CLI называет canonical fact episode fallback, а previous CLI также опускает snapshot. Quote verification и существование канонического факта — разные свойства. Эти ошибки не устранены сменой grading. После capture в references внесены соответствующие короткие правила, оба skill прошли metadata validation; на этом историческом checkpoint изменённые инструкции и v4 ещё не прошли новую динамическую квалификацию. C2 по-прежнему NO_GO.

## Практическая интерпретация

Сильная сторона системы — проверяемые границы: bi-temporal/authority сценарии, source identity, неизменность фактов при heat updates, перенос и обратное восстановление статистики. Эти контракты подтверждены конечными детерминированными сценариями; их можно воспроизвести без модельного сервера. Восстановленный закрытый снимок позволяет менять retrieval без повторной дорогой formation.

Основная слабость — превращение найденного текста в достаточное и правильно использованное свидетельство. До исправления отбора нужный источник922 был в базе и среди допущенных кандидатов, но не в доставленном контексте. Отдельно reader ошибался даже при достаточном source. Формат, наличие буквальной цитаты и выполненный tool call сами по себе не подтверждают правильного решения агента. Поэтому следующий прирост следует искать на установленной границе, а не в общем увеличении top-k, token caps или числа повторов.

Измеренная precision extraction стала лучше, но полнота не выросла. Для практического использования это означает меньше ложных сущностей при сохранённых пропусках; этого недостаточно, чтобы обещать полное восстановление знания по любому вопросу. Динамические навыки обнаружили незавершение и пропуски обязательных действий, а не доказали, что более длинная инструкция улучшит поведение. Обоснованная следующая мера — короткая автономная квалификация с измеренной стоимостью и точным выходным критерием.

## Что хорошо, что плохо и конкретные действия

| Приоритет | Наблюдение и причина | Доработка и честная приёмка |
| --- | --- | --- |
| P0: reader и цитирование — исходная рекомендация реализована, качество ещё FAIL | Source-range35/40 values,39/40 binding,17/40 proof,16/40 strict;19 правильных значений не покрывают gold,3 unresolved-scope reasoning misses и2 output-contract misses. | Сначала простой приватный контракт: выбрать existing source item целиком коротким pinned handle; consumer проверяет identity и возвращает raw source в прежнем8000-scalar budget, не подставляя ответ. Так closure не копируется вручную. [Аудит размеров](../../evals/longmemeval_v2/results/2026-11-27-source-range-qualification/whole-item-feasibility-v1.json): все40 control catalogs вместе ≤4757 decoded scalars; V7 отдельные items1747–1886, но5/7 полных catalogs превышают8000. Выбирать релевантные items, не всё автоматически. Whole delivered item не равен полному исходному episode: upstream clipping остаётся явным. Proof bundles добавлять только при измеренной необходимости oversized sources; opaque/clipped tails сохранять явными. Public RED: чужой source, отсутствие closure, conflicting repeated anchors и неподдерживаемый exact value. Новая независимая source-reviewed выборка и один конечный capture; value/binding/proof/faults/cost отдельно.40-case FAIL не пересчитывать; default не менять до all-case gate. |
| P0: потеря нужного источника — закрыто | Независимый33-source RED подтвердил потерю carrier после admission на rank25. V5 достаточность6/7; после узкого правила для UI-вопросов с двумя цитированными опорными именами V7 достаточность7/7, strict5/7, runtime7/7 и native8/37. | Исправление принято для этого development gate: все limits/policy/time сохранены; отдельный unrelated-dispute RED устранил ложный приоритет цитат. Старый V5 FAIL остаётся. Дальнейшее расширение grammar требует новой независимой регрессии; полный gold span не нужен для достаточного локального отношения. |
| P1: стоимость чтения | Логические суммы content-проекций двух lexical pools в922/d6 — примерно180–195 MB; это не RSS или engine/network bytes. Из 30 terms24 общие, но full SQL hashes различны. V5 native retrieval wall262 с против 203 с у v4, непарное сравнение. | Сначала измерить по стадиям rows/bytes/time и тождество read view, cutoff, type, limit, alias expansion и rank/provenance. Узкая per-term проекция и late payload fetch уже реализованы. Сначала отделить стоимость чистого vocabulary от query-dependent best_terms/pool weights; прототипировать только доказанно повторяющуюся чистую работу по точным входам. Сохранить обе семантики direct/alias, доступ, историю, candidate ranking, source provenance и failure-inclusive deadlines. Полный отказ от второго прохода без эквивалентности не обоснован. |
| P1: агентское завершение — исторический диагноз, новая v4 проверка ниже |Новая серия:37/44 finishes,20/44 full, current10/22; inference timeouts0. Конкретные причины: потерянный source_episode, guessed explain fields, неверная классификация note, повторные окна и пропущенные ограничения. | В existing skill references явно закрепить передачу returned item целиком с top-level source_episode; selectors только assemble, source t_ref отдельно от retrieval snapshot. Через public play controls проверить корректный отказ/восстановление и завершение после достаточного окна. Runtime recovery уже исправлен детерминированно, его динамическая квалификация не выполнена. Один новый finite capture на действительно новых action/claim задачах; budget180/trial и global cap регистрировать до outputs, не добавлять retries.20s/request не объявлять end-to-end20s. |
| P1: справедливость evaluator | Frozen sequence/canonical-fact/provenance-page predicates отвергают часть честных source-bound ответов; advice/action неоднозначен. Старый8/32 и новый20/44 FAIL сохранены. | Следующая версия operation predicate отдельно оценивает sufficiency и canonical coverage, принимает source-bound authorized readback и явно ограниченный episode fallback; exact-source/time/selected-ID controls, extra mutation и failures остаются жёсткими. Нужная source continuation не требует полного provenance обхода, если итог явно partial; требование полного цитирования задаётся отдельной action task. RED для wrong source/episode/fact/snapshot и false verification; GREEN для допустимого fallback и ограниченного readback. Старые метрики не пересчитывать в успех. |
| P2: extraction | Precision выросла.600→.750, recall/link completeness остались.667 и 6/9. Остались `Das Paket` FP, `3M`/`Studio54` FN; `Project Cedar`/`Cedar` — naming ambiguity. | Новый независимый source-role/span набор с genuine/manual opposites; определить canonical naming policy до relabel. Исправлять owning admission/detection по RED→GREEN без whitelist брендов. Отдельно оценить production-configured provider; не удалять прежнюю проекцию молча. |
| P2: эксплуатация fact_access | Approved 057 и native recovery3/3 прошли; high-key prototype уменьшил изолированную combined стоимость, но свежая пара не установила общей latency guarantee. | При раскатке закрыть старые writers/workers, проверить backup и exact reconciliation, переключить чтения/записи вместе. После новых side writes rollback требует проверенного bounded replay или восстановления согласованного snapshot. Следовать runbook; deployment и remote-engine drill в этом этапе не выполнялись. |
| P2: provenance UX | Handles проиграли raw IDs по frozen schema: raw4/4, handles1/4. Quote/value8/8 не гарантируют source binding. | Сохранять текущий default. Новое сравнение source-bound задач измеряет value, source binding, exact quote и output schema отдельно; неизвестные channels, IDs и borrowed quotes отклоняются. |
| P3: независимая польза | Два новых qualified autonomous workflows не получены; pilot discordance и мощность неизвестны. | [C2 admission — NO-GO](../superpowers/specs/2026-11-27-independent-memory-benefit-decision.md). После квалификации — unseen families, failure-inclusive paired pilot, existing exact power planner и достаточная confirmation внутри измеренного budget. Раскрытые 7 вопросов не заменяют pilot. |

Это план следующих доказуемых улучшений, а не утверждение, что все перечисленные причины уже установлены или все модели будут работать правильно. Детерминированные regression gains подтверждают конкретные контракты. Общее ускорение, независимая польза и универсальная корректность остаются отдельными гипотезами.

## Порядок цикла и условия остановки

Пункты 1–2 реализованы. Записи прогонов сохранены. Workflow v4 current6/6 прошёл малую development-проверку, reader49/56 не прошёл. Не выполнять эти пункты повторно как незавершённую работу. Следующие реализации — уточнение неоднозначных scope-задач и новый независимый extraction-эталон; ускорение — только после измерения неизменяемой стадии. Reader inference остановлен по gate; последующая raw-only проверка отклонена (обновление28-Nov ниже). Пункты3–5 остаются условными следующими исследованиями, а не разрешением повторять старые captures до успеха.

### Исторический порядок уже выполненного source-bound цикла

1. **Сначала точность workflow-оценщика и короткий контракт навыков.** В `evals/paired/skill_workflow.py` и public tests отделить authorized action от advice, source sufficiency от canonical fact coverage и source continuation от полного provenance обхода. RED: правильный текст с чужим source/episode/fact/snapshot; ложная verified-цитата; лишняя мутация; pending→episode-only. GREEN: настоящий ограниченный fallback, связанный readback, разрешённый partial finish. В `skills/memory-mcp/references/mcp-tools.md`, `skills/memory-mcp/references/memory-contract.md`, `skills/memory-cli/references/memory-contract.md` и `skills/memory-cli/references/commands.md` добавить только доказанно нужные инструкции: forwarding всего returned item, selectors в assemble, nonempty successful note=verified, compact исключает evidence. Ошибки runtime уже закрыты детерминированно; они не дают нового model pass. Сохранить старые captures и отдельные source hashes. Новый finite capture — только после ясных, выполнимых action/claim задач, с заранее закрытым эталоном; никаких переписываний старого FAIL.
2. **Упростить приватный reader-протокол до выбора исходного item.** В `evals/longmemeval_v2/source_references.py`, `reader_protocol.py` и public classifier/freeze tests добавить отдельную версию с коротким идентификатором, связанным consumer-side hash с доставленным raw item. Модель возвращает answer и выбранные items, consumer извлекает существующий текст целиком. Прежние exact value/8000-scalar/source/proof checks остаются, oversized selection — FAIL. RED: чужой/повторный handle, превышение бюджета, конфликтующие anchors, clipped/opaque UNKNOWN, вложенная scope и неверное значение с настоящей цитатой. Whole delivered item не восстанавливает отброшенный upstream хвост. Не строить bundle/index framework: измеренные items малы. После public GREEN — новые reviewed controls, один registered comparison при прежних256tokens/60s/request/1800s/capture/0retries. Прежний40-case FAIL остаётся. Full7 активируется только при all-case/no-regression gate; если gate снова FAIL, остановить inference, разбирать конкретные ответы, не подбирать серию протоколов до успеха.
3. **Снижать read cost на измеренной стадии, сохраняя семантику.** Owning files: `crates/memory-mcp/src/knowledge/queries.rs`, `memory/retrieval/lexical.rs`, `memory/retrieval/admission.rs` и existing `tests/retrieval_query_projection.rs`/`retrieval_query_batching.rs`. Сначала записать rows/bytes/time отдельно по direct/alias pools и late payload fetch на сохранённом закрытом store. RED через public retrieval: поздняя correction, спорный source, policy exclusion, same-snapshot повтор, quoted UI carrier на boundary, alias-only совпадение. Thin projection/late fetch уже существуют; не реализовывать их заново. Более узкий прототип может переиспользовать только query-independent vocabulary по точным content/index-key входам, сохраняя best_terms, pool-relative weights и tie order отдельно. Измерить эффект до расширения до DB reuse; одинаковые terms не доказывают эквивалентность двух разных SQL. Сравнить новую пару один раз, сохранить native8/8 и37/37, source sufficiency7/7, deadline и2048-byte packing. При регрессии отклонить candidate, а не увеличить limit.
4. **Отдельно исправлять extraction recall и роль сущностей.** Начинать с `memory/episode/entity_extraction.rs` и actual owning admission, установленного по trace; новые независимые span/role примеры до реализации. RED: legitimate alphanumeric organization/person, metric value вместо identity, manual resolve с допустимым именем; не whitelist `3M` или `Studio54` и не менять вручную gold под результат. Прежние TP6/FP2/FN3 и exact12/16 оставить baseline. Требовать снижения FP без потери legitimate identities и роста FN; отдельно измерять configured provider, не переносить regex/Anno результаты друг на друга.
5. **C2 — только после квалификации и проверки стоимости.** Нужны две действительно независимые qualified autonomous captures, включая actual queries/time/formation и false premises, а не ещё один прогон раскрытых сценариев. Для небольшого следующего workflow capture заранее ограничить число trials и полный global deadline с setup/cleanup; например12×180=2160с плюс явно зарегистрированная startup/export allowance, а не подмена20s/request общим20s. Пропуски по deadline остаются в fixed denominator. Затем24-family paired pilot, реальные discordance и exact power planner; confirmation — только unseen families и рассчитанная мощность внутри budget. Нехватка мощности/ресурса сохраняет NO_GO.

Каждая реализация идёт вертикально RED→GREEN через существующий public seam; маленькие deterministic проверки выполняются первыми. Для reader и workflow нужен один обоснованный следующий capture, а не повтор всех исторических моделей/таргетов. Сквозную пользу и скорость можно заявлять только по отдельным надлежащим исследованиям; нынешняя задача даёт воспроизводимый диагноз и конкретные границы изменения.

## Проверка и артефакты

- [Полная история, audits, v3 reads и source review](../../evals/longmemeval_v2/results/2026-11-27-full-history-restore/README.md); [v4 preregistration](../../evals/longmemeval_v2/results/2026-11-27-full-history-v4/capture-registration.json).
- [Независимые short controls](../../evals/longmemeval_v2/results/2026-11-27-ordered-controls-independent-v2/report.json), [long controls](../../evals/longmemeval_v2/results/2026-11-27-ordered-controls-long-v2/report.json), [новый regression freeze](../../evals/longmemeval_v2/results/2026-11-27-ordered-relations-regression/registration.json).
- [Финальная сверка воспроизводимости и hashes](../../evals/longmemeval_v2/results/2026-11-27-source-graph-qualification/final-integrity.json):213 frozen prompts, deterministic replay сырых outputs,25 текущих Rust файлов, логи проверок и локальные ссылки проверены. Это аудит артефактов, не дополнительные production tests.
- [Source-ledger32 FAIL](../../evals/longmemeval_v2/results/2026-11-27-source-ledger-qualification/README.md), [source-graph48 FAIL и полный разбор](../../evals/longmemeval_v2/results/2026-11-27-source-graph-qualification/README.md).
- [Все 32 навыка после семантического review](../../evals/paired/skill-qualification-2026-11-27-dynamic-v3/adjudicated-summary-v1.json); [operation regrade](../../evals/paired/skill-qualification-2026-11-27-dynamic-v3/operation-regrade-v1.json); raw trials, blind pack и pinned sources рядом.
- [Extraction](../../evals/results/entity-admission-independent-2026-11-27/README.md), [source-only r29 refresh](../../evals/corpora/retrieval-quality-v1/native-preparation-refresh-r29.json), [durable cost](../../evals/results/durable-access-cost-2026-11-27/README.md), [citation failed v1](../../evals/paired/citation-usability-independent-2026-11-27/README.md) и [stored v2](../../evals/paired/citation-usability-independent-2026-11-27-stored-v2/README.md).
- [Историческая verification](../../evals/results/memory-quality-verification-2026-11-27/summary.json), [focused independent review](../../evals/results/memory-quality-verification-2026-11-27/continuation-focused-review.json). Production2270 и harness571 прошли; последующий equivalent slice fix перепроверен 6/6. Обязательный workspace clippy, eval-support clippy и fmt прошли. Python paired80/80, LongMem105 passed+11 skipped, SDK6/6 отдельно. [Последний verification receipt](../../evals/results/memory-quality-verification-2026-11-27/storage-isolation-verification-attempt3.json) ссылается на исходный успешный crate run; failed attempts1/2 сохранены. Candidate native/full-history результаты приведены выше и в V5/V7 receipts. Последние Python проверки: LongMem116 passed+11 skipped, paired80/80, SDK6/6; git diff --check прошёл. [Reader verification](../../evals/results/memory-quality-verification-2026-11-27/reader-source-graph-final-python.json). Независимый graph review:165 прежних prompts и243 raw ranges корректны; Important/Critical findings нет. [Последние clippy/fmt](../../evals/results/fact-access-isolation-implementation-2026-11-27/positional-final-readiness-checks.json) выполнены после последнего изменения Rust; после них менялись только Python/documents.

Raw stage traces и большой store сохранены локально с hashes; compact evidence, inputs identities и frozen sources находятся в tracked result directories. Unexecuted/superseded registrations и failed attempts сохранены как методологическая история, не как дополнительные успешные прогоны. Исходные captures не перезаписаны после hardening. Исторический MLX runtime остановлен после прежнего capture; для новой44-trial квалификации использован отдельный принадлежащий работе offline runtime, остановленный после её завершения; другие пользовательские процессы не затронуты. Проверенная часть закоммичена в master для minor2.1.0. После сбоя packaging smoke кандидата96998c43/run46048168019 исправлен только xtask-контракт redacted ошибок (RED→GREEN,102 xtask tests, required clippy/fmt). Новый точный кандидат6740421e/run46058402331 прошёл hosted qualification; immutable tagv2.1.0 создан. Первый dispatch46072830377 остановился до публикации; recovery46074161545 завершился SUCCESS и опубликовал те же проверенные байты. Независимо скачаны и сверены16/16 public assets; tag/source, OCI labels и version/SHA/latest digests подтверждены. [Receipt](../../evals/results/release-2.1.0-qualification-2026-11-28/recovery-publication-verified.json). Непрошедшие новые reader/workflow изменения отделены от кандидата. План и снимок остаются до приёмки.

Детерминированный этап whole-item выполнен:44 focused controls;171 scheduled reader tests,166 SDK passed/5 native-only skips. Три Important finding исправлены через RED→GREEN: невозможный при лимите oracle, non-scalar Unicode, stale cross-question handles.80 прежних prompts и80 case grades сохранены. [Receipt](../../evals/longmemeval_v2/results/2026-11-27-whole-item-contract/verification.json). Новых model calls0; dynamic gate остаётся не пройденным. После packaging fix отдельный hosted Docker HTTP smoke выявил отсутствие maintenance acknowledgement для disposable SurrealDB4; фактический current2.1.0 A/B локально подтвердил exit2 без acknowledgement и liveness200 с ним. Production Compose defaultfalse сохранён; CI-only fix6740421e.

## Следующие изменения по последним результатам

1. **Сначала reader semantics, без новых дорогих прогонов.** По семи сохранённым ошибкам различить отсутствие в raw source, ошибку derived navigation и неправильное чтение достаточного текста. Граф текущего reader не выражает каждую фильтрованную роль/иерархию и может не содержать одиночную navigation group. Его влияние пока гипотеза. В новой версии приватного контракта сравнить raw-only source с тем же whole-item selection, явно определить «следующий среди запрошенных peers» и различие None/UNKNOWN. Детерминированные контроли должны отклонять invented closure, конфликтующие anchors и hidden/clipped members; не вычислять answer из gold и не добавлять special-case имена. Лишь после source review и отдельной регистрации допустим новый короткий capture; нынешний FAIL не пересчитывать.
2. **Затем claims агента.** V4 operation predicate уже исправлен и протестирован; новая версия skills должна на фактических receipts сохранять canonical/fallback identity независимо от quote verification и сообщать фактический snapshot. Протестировать ошибочные и корректные финальные claims на recorded receipts, затем один новый unseen action cohort. Previous/current замораживать до outputs; current должен пройти все source/status/time/fault clauses, без retries и без потери прежних passes. Смена оценщика сама по себе не подтверждает навыки.
3. **Стоимость retrieval — после тождества результатов.** Existing SQL уже ограничивает per-term candidates и поздно читает payload внутри одного query view. Следующая работа — per-term ordered IDs/score, view/cutoff/type/limit и bytes до materialization. Только при доказанной эквивалентности сравнивать общий term-work или более тонкую границу hydrate, сохраняя direct/alias semantics, ranking, source provenance, доступ и temporal selectors. Не считать одинаковые totals доказательством одинаковых строк и не устранять второй проход вслепую.
4. **Extraction recall.** На новом source-role/span наборе воспроизвести3M/Studio54 misses и Das Paket false positive с допустимыми противоположными именами; policy canonical naming для Cedar определить до разметки. Цель — поднять recall при precision не ниже прежней и без whitelist брендов. Текущие12/16 exact и P.75/R.667 остаются baseline, не общей гарантией.
5. **Независимая польза — условная стадия.** Только после квалификации reader/workflow и formation: unseen history families, заранее замороженный failure-inclusive paired estimand, pilot и existing exact power planner. Если мощность не помещается в лимит, оставить NO_GO; не запускать confirmation на недостаточной выборке.

## Финальная проверка воспроизведения

Независимый review нового v4 и replay нашёл3 Important/0 Critical. Один RED→GREEN проход исправил допустимые source-only объекты и пробелы вокруг ID, отклонение отсутствующего episode/невалидного соседнего entry/legacy aliases, порядок загрузки архивного matcher и приём пустых request logs. Последний дефект также воспроизведён и исправлен в предыдущем44-trial replay. Журналы закреплены hash и сверяются с исходными числом запросов и outcomes, включая2 invalid_response. Это post-capture integrity, не новая preregistration.

Итог:140/140 paired tests;171 scheduled reader tests,160 portable passed/11 явно пропущенных SDK/native tests. Replay без binary/model/server воспроизводит44 прежних испытания с185 запросами и20 full,12 source-action с54 запросами и6 full,72 reader оценки с49/56 strict и56/56 proof. Подмена live matcher не влияет на архивную оценку. Новых inference вызовов при исправлении0; на этом историческом checkpoint v4 и изменённые skills ещё динамически не квалифицированы. [Проверки, hashes и RED/GREEN логи](../../evals/paired/source-action-qualification-2026-11-27/postcapture-verification-v3.json).

## Уточнение границы оптимизации retrieval

Проверка текущих исходников подтверждает: `knowledge/queries.rs::build_select_lexical_candidate_batch_query` уже сортирует узкие per-term записи и загружает payload после объединения. Предлагать этот приём как отсутствующий неправильно. `memory/retrieval/pipeline.rs::retrieve_fact_channels` отдельно выполняет direct и alias-expanded чтения, сохраняя разные native/alias роли. Исторические V5 receipts показывают два247-record пула по89 863 088 content bytes и90 словарей для922, два260-record пула по97 376 877 bytes и104 словаря дляd6. Это логические суммы повторяющихся проекций, не RSS, сетевой трафик или прочитанные engine bytes; равные totals не доказывают равные строки.

Более узкая гипотеза перед DB-cache: повторно использовать только чистые словари по **точным** content/index-key входам в пределах одного assemble. В `lexical.rs::lexical_candidate_features` структура `ContentLexicalFeatures` содержит не только vocabulary, но и **query-dependent `best_terms`**; anchor weights также зависят от текущего пула. Перенос существующего cache целиком между direct/alias запросами с ключом только content исказит ranking. Следовательно, сначала отделить измерение query-independent tokenization от query-dependent matching/anchor/ranking; при прототипе переиспользовать только первое. Не удерживать неограниченные копии больших payload ради cache hit и не выводить равенство из одного source ID или digest без проверки точных данных.

Детерминированные контроли следующего прототипа: одинаковый source с разными query terms должен сохранять разные `best_terms`/ранги; одинаковый content с другими index keys — разные index признаки; изменение списка/порядка кандидатов — прежние pool-relative weights и tie order; изменённые cutoff/access/types/revision не получают закешированные DB rows. Через существующий публичный assemble seam сравнивать полные ordered fact/source IDs, provenance, temporal selectors и content/quote bytes, а не только число результатов. Лишь затем один заранее ограниченный local alternating cost comparison с сохранёнными faults и памятью; выигрыша пока не заявлено. Это уточнение плана по фактическому коду, не реализованный cache и не новые benchmark результаты.

## Raw-only reader: выполненное упрощение, без новой inference

Выполнена детерминированная часть первого следующего шага: новый приватный `source-item-raw-final-first` передаёт исходные тексты и те же question-scoped handles без derived graph. Item-only freeze также больше не строит граф. Старое имя whole-item снято с live registration; его закрытые captures воспроизводятся архивными модулями. Range/graph prompts сохранены. Ни source oracle, ни answer matcher, ни8000-scalar cap, ни proof/fault criteria не ослаблены.

175 reader tests:164 portable pass,11 явных SDK/native skips;96 legacy prompts совпадают,56 delivered source messages совпадают,56 старых output classifications совпадают. Три archived capture replay проходят без inference. Текст сообщений shared40 уменьшился159882→99151 UTF-8 bytes (38.0%), fresh16 —28373→18805 (33.7%). Это размер content, без wire framing/tokenizer; ускорение и semantic gain не измерены. Новый независимый review этой узкой доработки не нашёл Critical/Important. [Receipt и воспроизводимая проверка](../../evals/longmemeval_v2/results/2026-11-28-raw-item-contract/verification.json).

Следующий reader gate остаётся отдельным: проверить новый raw-only контракт на заранее source-reviewed, явно зарегистрированных inputs с теми же строгими clauses. Сейчас protocol динамически UNQUALIFIED;49/56 whole-item FAIL,6/12 workflow FAIL и C2NO_GO сохранены. Новая версия контракта сама по себе не разрешает повторять прежние вопросы до успеха. Исторический workflowFAIL6/12 также сохранён; последующая новая v4 development-проверка описана ниже.

## Claims: разные признаки проверки цитаты и источника

Повторный source-разбор четырёх timed finals подтвердил конкретную границу: все4 recall/explain receipts содержат canonical `fact:…`, точный полный source window, `quote_supplied=false` и `quote_verified=false`. Последний флаг означает отсутствие переданной цитаты для сравнения, а не провал проверки источника. Это подтверждено `public_citation` в текущем Rust-коде: `quote_unverified` добавляется лишь при supplied quote без совпадения. Две CLI finals ошибочно объявили fallback; две MCP finals заменили actual snapshot на source `t_ref`, а предыдущий CLI также пропустил snapshot. Решение и source/episode IDs правильны во всех4.

Старая формулировка reference про «неверифицированный excerpt» могла смешивать эти признаки; её причинное влияние не измерено. Обе task-selected references теперь различают supplied quote, exact source window, scope/completeness и entailment. Это короткая корректировка контракта по исходникам; quick_validate обеих skills проходит, на момент этого source-only уточнения новое агентское поведение ещё не было квалифицировано; последующая v4 проверка описана ниже. [Receipt, trace hashes, прежние references и новые hashes](../../evals/paired/claims-diagnostic-2026-11-28/receipt.json). Ни frozen6/12, ни C2NO_GO не пересчитаны. Следующий unseen workflow cohort должен отдельно требовать фактический snapshot и canonical/fallback identity независимо от quote comparison.

## Граница интерпретации UI-ошибок

Семь whole-item misses относятся к замороженному контракту, а не к семи доказанным дефектам памяти. Один — output-contract (`button 'Granite'` вместо label), при правильной сущности. У `graph-opaque-repeat` вопрос «which button follows Dock» не уточняет same-level против обхода вложенной группы; conservative gold требуетUNKNOWN, но ответLagoon соответствует интерпретации фильтрованных siblings. В `item-v3-nested` same-level явно задан, поэтомуArchive однозначен. Это дополнительный риск формулировки, а не основание ретроспективно засчитать успех или исправить gold.

В будущем source review должен до outputs задавать порядок (immediate sibling, next matching sibling или recursive traversal), допустимость раскрытия вложенных групп и условияUNKNOWN/None. Нужны парные примеры с одинаковым деревом и разными явно заданными вопросами, а не названия-исключения. До такого исследования49/56 остаётся честной метрикой соответствия зарегистрированному контракту; трактовать87.5% как общую semantic accuracy агента или качество памяти нельзя.

## Первая v4 проверка workflow: итог 28 ноября

Новые Sable/Tern/Cinder источники, две поверхности и два skill-arm: current6/6 full против previous4/6; операций12/12, semantic10/12. Оба предыдущих timed ответа смешали canonical fact и episode fallback, несмотря на правильное значение и snapshot. Текущие ответы сохранили оба временных селектора и revision, source identity, partial completeness и ограничения quote. Это подтверждает применимость короткого разъяснения на данном наборе, но bundled design и primary non-blinded review не дают причинного или общего эффекта. Предварительная независимая проверка источников:0 Critical/Important.

141/141 affected paired tests; replay воспроизводит12 grades и54 requests без inference. Reader детерминированно164 passed/11 explicit skips; его исторические49/56 и raw-only UNQUALIFIED не изменены. Фактические timestamps, лимиты, нулевые retries и cleanup сохранены. [Полный локальный отчёт](../../evals/paired/source-action-v4-qualification-2026-11-28/README.md).

## Стоимость workflow и реализуемость C2

Из сохранённых54 request receipts:27 запросов на arm, previous/current prompt tokens87429/89722, completion2183/2198, reported cached prompt tokens70351/76088. Сумма trial wall219,365/212,179 с; это не доказанное ускорение: отличаются cache reuse, порядок и bundled intervention. Все12 полных задач заняли больше20 с; максимум46,223 с.20s/request нельзя использовать как измеренный20s/task в C2. Разность trial/request включает host/tools и прочие промежутки, а не выделенную стоимость memory storage.

При нынешнем180s whole-trial cap и условном30s formation24-family×2-arm pilot имеет planning bound10080 с ещё до startup/export, больше7200 с всего предполагаемого исследования. Это не прогноз и не активация регистрации. До C2 нужно квалифицировать целый workflow и его resource bound либо явно пересмотреть дизайн/ресурс, не срезая неудачные trials и не объявляя недостаточно мощную выборку подтверждением. [Расчёт по записанным receipts](../../evals/paired/source-action-v4-qualification-2026-11-28/descriptive-cost-v1.json) не требует модели.

Уточнение полного request accounting новой v4:54 исследовательских inference-запроса плюс1 сохранённый startup preflight =55 фактических вызовов модели. Startup занял1,179 с, reported15 prompt/8 completion tokens; он не входит в12 scored trials. Полный response сохранён отдельно, total startup/cleanup уже включён в444,589 с. Health probes не являются inference.

## Source-разбор без нового модельного прогона

[Семь сохранённых ошибок](../../evals/longmemeval_v2/results/2026-11-28-reader-source-diagnosis/source-audit.json) связаны с точными входами, raw output и frozen grade. Во всех7 выбран доставленный источник и покрыт прежний proof oracle. Это локализует наблюдаемую проблему после доставки конкретного текста, но не доказывает общую полноту upstream formation. Для каждого случая указан следующий противоположный контроль: согласованные/конфликтующие anchors, opaque/closed, clipped/closed, filtered/recursive hierarchy, label/output-contract. `graph-opaque-repeat` оставлен как риск неоднозначного вопроса, без пересчёта49/56. Уточнение вопросов и source review должны предшествовать любому новому capture; не добавлять угадывание answer из эталона в production или scorer. Новых inference вызовов0.

## Следующий extraction-диагноз: измерить границу, не расширять grammar вслепую

Текущий `extract_entities` сначала вызывает выбранный NER, затем добавляет только ограниченный grammatical subject, затем выполняет scalar admission и resolve. `grammatical_subject_candidate` срабатывает лишь на explicit subject или на единственный поддерживаемый reporting marker; предложения `3M manufactures adhesives.` и `Studio 54 reopened.` таких markers не содержат. Это объясняет отсутствие grammar fallback по исходникам, но ещё не устанавливает, выдавал ли NER кандидата и на какой границе он исчез. Старый capture сохраняет только конечные entities/facts/links, поэтому приписывать все FN admission было бы неверно.

Следующий вертикальный TDD-срез: через существующий public extraction seam сохранить наблюдаемые candidate receipts выбранного provider и конечные identity/source links для новых alphanumeric и common-noun противоположных примеров. Зафиксировать exhaustive span/role oracle и canonical-name policy до outputs. Затем исправлять только установленную границу; не добавлять `manufactures`/`reopened` или названия брендов как whitelist ради этих четырёх раскрытых предложений. Для observational capture отдельно нужны bounded startup/calls и запись каждого terminal до следующего случая: нынешний ignored16-case probe пишет общий JSON после цикла, поэтому его файл не доказывает сохранение частичного прогресса при аварии процесса. Старые16/16 completed и P.75/R.667 остаются прежними измерениями; это ограничение будущей диагностики, а не обнаруженный пропуск в их denominator.

## 28 ноября: фактическая NER-граница измерена

[Stage diagnosis](../../evals/results/entity-stage-diagnosis-2026-11-28/README.md):16/16 raw/admitted и16/16 resolved terminals,0 faults; конечные predictions16/16 совпали с историческим capture. У3M/Studio54 raw detections пусты; Das Paket/Project Cedar приходят какPER и сохраняются после resolve. Следовательно, эти пропуски не установлены как потери admission/resolve. Наблюдатель прошёл RED→GREEN и public output parity;109 NER regressions passed,1 ignored,2 observer contracts passed, required workspace clippy/fmt passed. Это диагностика без улучшения метрик; reader49/56 и C2NO_GO неизменны.

## 28 ноября: первый admission-фикс и критическое ревью

[Closed storage-quantity repair](../../evals/results/entity-quantity-admission-2026-11-28/README.md): новый20-case development baseline имеетTP10/FP5/FN2, кандидатTP10/FP4/FN2; precision.667→.714, recall.833→.833, exact15→16/20. Предыдущие16 predictions неизменны. Измерено устранениеMB false identity в закрытой числовой quantity; missing3M/Studio54 и типизация не исправлены. Противоположные company/staff/previous-sentence/previous-field случаи прошли6/6; observer2/2,NER109 passed/1 ignored, extraction contract7 passed/1 ignored, fingerprint projection и manual identity preservation прошли.

Один свежий review:0 Critical/1 Important; один исправляющий проход ограничил quantity текущей строкой и исключил trailing-dot sentence prefix. Исходный KB/NASA reproducer сливал имена уже в NER, поэтому actual admission RED подтверждён на корректном KB supplier контроле. Повторные deterministic captures20/16 сохранили name outputs. Required workspace clippy/fmt прошли. Fingerprintv4 создаёт новые projections, не перезаписывает старые. Actual native source preparation запущен отдельно; retrieval no-regression пока не подтверждён. Полная цель остаётся открытой: [completion matrix](MEMORY_QUALITY_GOAL_AUDIT_2026-11-28.md).


## Обновление28-Nov: v4 совместим, две альтернативы отклонены

Фактическая source-only подготовка с Anno identity-admission v4 сохранила все37 per-case инвентарей и927 фактов с привязками к эпизодам. Active r30 обновлён из нового readback; прежние запросы, источники, gold, бюджеты и шесть порогов1.0 сохранены. Native retrieval37/37, все шесть метрик1.0,230.146s с cargo startup. Подготовка134.418s; каждый процесс имел отдельный внешний600s предел. Это подтверждает отсутствие регрессий на данном development-профиле, без заявления об общем ускорении.

| Проверка | Прежний результат | Новый результат | Решение |
|---|---:|---:|---|
| Storage-quantity admission, prospective20, exact имена |15/20|16/20|Узкое исправление; TP10/FP5/FN2→10/4/2, old16 неизменны|
| Локальный GLiNER, те же20, exact имена до resolve |16/20 Anno v4|11/20 GLiNER|Default не менять; исправление3M/Studio54 сопровождается новыми потерями/FP|
| GLiNER, original16, exact имена до resolve |12/16 Anno v4|10/16 GLiNER|Компонент не квалифицирован как замена|
| Reader whole-item с навигацией → raw-only, strict/value |49/56|41/56|FAIL:3 gains,11 losses; не принимать|
| Reader source binding / proof |56/56|56/56|Доставка источника исправна; семантическое использование остаётся слабым|

GLiNER выполнен один раз,36/36 завершений,0 faults/retries,19.480s включая cargo startup. Имена и пары имя/тип посчитаны отдельно. Его public candidates не равны raw model spans или конечным resolve-результатам. Type-эталон primary-authored; venue/business против place требует дополнительного уточнения, старый label не менялся. Union двух providers не обоснован: вместе с находками он добавит ложные идентичности.

Raw reader: один task capture56/56,0 request faults/retries; перед ним один sandbox/Metal startup fault с0 task calls, сохранён отдельно. Standalone MLX offline использовал кешированные веса, без LM Studio service/remote inference. Owned runtime остановлен. Median/p95 запросов3.387/5.778s против прежних2.945/6.824s — описательно: прогоны непарные по времени, native retrieval выполнялся одновременно, отличаются prompts/cache. Общее221.521s нельзя сравнивать с прежним319.323s на72 calls как ускорение. Нельзя приписать эффект одному графу: вместе с навигацией менялись explanatory instructions. Полный7-case reader не активирован; C2 NO_GO.

Новый scope-review:0 Critical/2 Important. Model-free replay сначала требовал локальные веса; исправлено, отсутствие чтений model-файлов и неизменность всех метрик проверены. Для reader выявлен cooperative deadline вместо внешнего whole-process watchdog; архив и qualification явно помечены, hard-bound гарантия не заявляется. Перед любым следующим native capture нужны RED→GREEN проверки внешнего watchdog на зависании validation/startup и освобождении owned descendants. Watchdog затем реализован и проверен на синтетических lifecycle-контролях (см. followup ниже); будущий coordinator должен соблюдать контракт наследуемой process group. Пересчёт завершённых56 ответов от этого не меняется. Связь каждого terminal с зарегистрированными question/variant проверена.

Актуальные receipts и model-free replay: `evals/results/entity-quantity-admission-2026-11-28/`, `evals/results/entity-contextual-backend-2026-11-28/`, `evals/longmemeval_v2/results/2026-11-28-raw-item-qualification/`. Required workspace clippy, fmt и15 целевых contract-тестов проходят (один отдельный observation-test ignored). Старые ошибки и неуспешные альтернативы сохранены. Общий план не закрыт: далее точные source-scope/naming контракты и исправления владельцев стадий, новые coordinator запускаются только под проверенным watchdog; C1/C2/C3/D2 и historical inventory остаются в полной матрице.


Watchdog followup28-Nov: implemented `evals/longmemeval_v2/process_deadline.py` through public CLI RED→GREEN. Blocked validation and surviving owned runtime were reproduced; the inherited POSIX group is now killed on deadline and normal coordinator exit, with bounded5s child-reap grace and preserved nonzero exit. Four lifecycle controls and98 affected reader/transport/lifecycle controls pass, without models. Receipts: `evals/longmemeval_v2/results/2026-11-28-raw-item-qualification/watchdog-fix/`. This does not change the archived capture's cooperative-only execution or its FAIL grade. A future newly registered coordinator must run all validation/startup/capture inside this watchdog and keep descendants in the inherited group; detached/external processes are excluded. No new model call is authorized by these tests alone.


28-Nov source-role review: corrected public repeat-mention reproducer `The project named Larch is approved, and Larch met Mira Bennett.` observed RED (person instead of project), then GREEN after retaining explicit declaration provenance during same-name candidate merging. The reviewer’s original two-sentence example passed because actual NER emitted only the first Larch; that observation is retained rather than misreported as RED. Role4/observer3/quantity6 pass. Post-review actual20 raw/admitted predictions and resolved name/types equal the pre-review v5 capture, every link points to its own episode. End-to-end typed exactness12/20→13/20 is an exposed, primary-authored development result, not independent qualification. Initial v5 native source-only readback equals all37/927 r30 fact/episode multisets; active r31 was copied from that readback, gold/cases/floors unchanged. Post-review native preparation exactly matches the initial v5 inventory and metadata; r31 now binds the final readback. Final post-review native retrieval passed37/37, invalid0, six unchanged1.0 floors,246.695s including cargo under600s external bound. Early native run is retained as pre-review evidence only. Required post-review workspace clippy passes. No new MCP surface, dependencies or migrations.

Final source-role qualification receipt: `evals/results/entity-source-role-2026-11-28/current-qualification.json`. Model-free replay verifies actual20 raw ranges, candidate/resolve parity, exact durable links and typed12/20→13/20; unchanged case gold matches HEAD. After review: production NER109 pass/1 ignored;13 targeted contracts;92 reader/source/watchdog controls. Owned Rust formatting passes. A later workspace fmt check flags unrelated concurrent `service/reembed.rs` edits, left untouched; the earlier passing clippy does not qualify arbitrary later edits. Reader-traversal-v1 has12 prospective primary-authored controls and a validated source-proof registration,0 model calls, no acceptance claim. Full goal remains open.

### 28 ноября: регистрация исправленного reader и граница extraction

Семь замечаний final review исправлены одним проходом; исходная регистрация
сохранена как rejected-before-inference. Новый reader использует наблюдаемое
дерево исходника и owned stdin/stdout вместо HTTP-runtime. 139 детерминированных
контролей прошли; все504 старых сообщения и полные старые оценки35/40+14/16
совпали. Исправленный development-набор68 заморожен до capture: требуется68/68,
порядок/кратность2/2, нулевые потери прежних49 успехов, полные source/proof
связи и безошибочный учёт запросов. Прогон только локальный Apple Silicon,
без LM Studio service, с внешним1800s пределом. Пока нет terminal и replay,
результат неизвестен; это не подтверждение улучшения памяти или допуска C2.
Артефакты: `evals/longmemeval_v2/results/2026-11-28-source-tree-qualification/`.

Дополнительно пересчитаны фактические стадии20 extraction-проб:20 raw NER
детекций до admission →14 кандидатов →те же14 resolved identities. Из12
эталонных упоминаний10 имеют точный raw span и допущенное имя,6 — правильную
финальную пару имя/тип. Все расхождения семи случаев начинаются до resolve;
привязки всех20 случаев к собственным эпизодам сохранены. Это локализует
следующее исправление в detection/boundary/role/admission, не в identity resolve.
Разметка primary-authored, включая ограничение venue/company; новые числа не
являются независимым подтверждением качества. Проверяемый разбор:
`evals/results/entity-source-role-2026-11-28/remaining-stage-errors.json`.


28-Nov observed-tree terminal result: one owned-stdio native Apple Silicon capture completed68/68, faults0, source/proof68/68, ordered controls2/2. Strict53/68: old shared40=28/40, fresh16=13/16, new traversal12=12/12. Original56 regressed49/56→41/56, with10 lost successes and2 gains. Candidate REJECTED under the unchanged gate; full-history7 NOT_ACTIVATED and C2 NO_GO. Median request5.063s, nearest-rank p95=17.942s; backend/cache/prompt differences prevent a causal acceleration claim. Captured cleanup_seconds measured a redundant close, not shutdown latency: do not use it as timing evidence. Public controlled orchestration reproduced this instrumentation bug and now measures actual context exit (10s controlled clock); archived capture and pins remain unchanged. Evidence: evals/longmemeval_v2/results/2026-11-28-source-tree-qualification/{comparison,failure-analysis}.json.


Final source-declaration v7 receipt: evals/results/entity-source-declarations-2026-11-28/current-qualification.json. Actual20 typed13→15; legacy16 names unchanged. Offline native source-only preparation preserves all37/927 inventories, active r32 binds actual v7 metadata; source/cases/gold unchanged. Native retrieval37/37, invalid0, six unchanged1.0 floors,206234ms suite duration. Production NER109 pass/1 ignored, targeted21 pass, portable reader140 pass, required workspace clippy and owned Rust formatting pass. Optimized-Python model-free replay verifies actual schedules, current raw ranges, candidate/resolve parity and exact own-episode links; old legacy baseline did not record raw ranges. Scope is exposed development qualification, not independent memory-benefit confirmation. Reader FAIL, full-history NOT_ACTIVATED, C2 NO_GO; detection/type and agent workflow debts remain open.


28-Nov continuation: v3 instruction repairs role-defined successor semantics. One failure-enriched12-call native pilot completed: strict4→11/12, value/source/proof12/12, zero faults, no lost prior passes. Remaining role:null versuslink error is a verified overspecified item-task annotation. Old pilot remainsFAIL; corrected-annotation replay12/12 is explicitly post-hoc calibration. New separate target-role annotations for8/68 tasks retain all answer/proof labels and other60 intents. Full68 candidate is frozen and running locally under1800s watchdog; no qualification/full7/C2 success claimed yet. See full-goal audit and navigation-relations-{pilot,qualification} artifacts. Added NER confidence observation proves a global cutoff would remove valid Das Gupta together with false Das Gerät (both0.6); no threshold change, raw/admission/resolve unchanged20→13→13. Required workspace clippy and152 portable reader controls pass.

### V3 terminal qualification and next bounded repair

The sole full68 source-query-relations-v3 qualification is FAIL46/68, value66/68, source/proof67/68, ordered2/2. Old56=37/56;15 prior successes lost. Twenty outcomes have correct value/proof but wrong intent; one relation returns the wrong value, one operation/anchor envelope is invalid. Inference0 faults, all68 journals complete, worker reaped. Outer612.142s; request median8.923s,p95=11.642s. Prompt plus annotation changes differ from v2, so this is not a causal prompt comparison. Artifacts and model-free archived replay: evals/longmemeval_v2/results/2026-11-28-navigation-relations-qualification. Full7 NOT_ACTIVATED; C2 NO_GO.

A separate zero-call full7 applicability inventory establishes anonymous scopes/incomplete main regions. First opt-in anonymous-scope slice is RED→GREEN with5 durable controls and76 affected tests passing; fresh independent scoped review finds0 Critical/Important/Minor. Existing defaults and closure/all-occurrence conflicts unchanged. Bounded region/disambiguation and reader intent selection remain open; no further model repetition is justified by this syntax slice. NER confidence diagnosis preserves20raw→13admitted→13resolved→13own links and rejects a global cutoff because valid Das Gupta and false Das Gerät both score0.6; no algorithm gain is claimed.

### Explicit source regions and second contextual NER diagnosis

Source-only observed-region capability now supports empty accessible scope labels, exact positive member context and unique inclusive child bounds. Public RED→GREEN tests establish local closure without treating a clipped whole page as complete. Fresh review Important malformed-row discriminator loss was reproduced/fixed once.96 affected portable tests pass;179 actual old default query results unchanged. Literal authored queries now reproduce7/7 frozen full-history structural outputs and were independently source-reviewed, including duplicate directory lists and nine customer actions. This is model-free component feasibility, not participant accuracy/full7 activation; failed v3 and C2 NO_GO remain unchanged. Artifacts: evals/longmemeval_v2/results/2026-11-28-full-history-navigation-applicability.

Existing local LFM2-GLiNER native CPU provider comparison completes36/36,0faults,11.272s. Versus current Anno v8, role20 exact names18→16 and typed16→15; legacy names12→11. Name precision improves on role20 but recall falls91.7%→66.7%, with seven lost correct identity occurrences across cohorts. REJECT_DEFAULT_REPLACEMENT; no provider/default/threshold change. Fresh review Minor typed-only gate omission fixed via optimized public CLI RED→GREEN under user all-defects instruction; actual predictions/metrics unchanged. Source/candidate evidence only, no raw-span, resolve, independent quality or speed gain. Artifact: evals/results/entity-lfm2-component-2026-11-28. Required workspace clippy and owned Rust formatting pass.


### 28-Nov intent-first source pilot

Registered two-phase reader v5 completed once locally on native Apple Silicon:
strict9/12,value11/12,source/proof12/12,ordered2/2,24 requests,0 faults.
Outer231.066s, request-sum case median18.148s/p9525.411s;17856 prompt/2487
completion tokens. Frozen replay agrees normally/optimized and metrics rederive
exactly. Four gains/two losses versus exposed nonreasoning7/12; no causal
improvement/speedup or independent memory benefit established. Three residual
failures are traversal mismatches, including two coincidentally correct values.
FAIL/full7 NOT_ACTIVATED/C2 NO_GO. Next intervention must preserve semantic
traversal before source binding, with nested-node counterfactuals and no weakened
no-loss gates. Original extraction20 remains typed16/20,names18/20; external
D2/B6 inputs are still outstanding. Evidence:
`evals/longmemeval_v2/results/2026-11-28-intent-first-source-pilot/README.md`.


### 28-Nov traversal/selection separation terminal

Semantic traversal is now bound before source exposure. Public counterfactuals
separate literal children,semantic list members and recursive descendants.
Controlled original3 replay3/3; actual bounded v7 model capture also strictly
passes all3. Preserve unchanged old gold and wrong-query-with-correct-value fails.
Overall candidate remains rejected8/12,value/source/proof11/12,ordered2/2.
Compared with v5:three gains,four losses (three next-versus-adjacent choices and
one malformed array).23 successful requests,one conditional binder absent;
resource/accounting acceptance fails. Outer110.070s,no retries/no remote inference.
Earlier v6 failed2/12 after a selector timeout and9closed-worker refusals;
retain that separate failure.400 portable tests,11skipped,0failures;27focused
optimized checks; independent scoped review no blockers. Old archives replay
identically. Full68/full7 remain NOT_ACTIVATED,C2 NO_GO; no general memory-benefit
or no-regression claim. See evals/longmemeval_v2/results/2026-11-28-bounded-intent-source-pilot.


### V8 explicit selector and full68 terminal (28-Nov)

The finite58-choice selector and explicit immediate-versus-skipping vocabulary
fix all four targeted v7 failures in the sole successful local pilot:12/12 strict,
source/proof12/12,ordered2/2,24 successful calls,0faults. An earlier infrastructure
launch failed before any completed model reply because MLX performs terminal-EOS
lookahead; its failed capture remains retained. Public EOS RED→GREEN and exact
unchanged-packet recovery preconditions are archived separately.

Full68 is now TERMINAL REJECTED: strict/value61/68,source/proof68/68,ordered2/2;
136/136 actual requests successful,zero missing/faults/retries,worker reaped.
Four original49 successes lost. Outer521.451s,request median2.951s/p957.479s;
85577 prompt/4767completion tokens. Normal/optimized archived replay agrees.
No full7/C1/C2 activation and no independent benefit or causal acceleration claim.
Evidence:evals/longmemeval_v2/results/2026-11-28-explicit-selector-qualification.

Seven failures have explicit owners: one source representation mapping error,
two direct-answer sentence/value formatting errors,two ignored among-links
comparison universes,one wrong bound container,one missed recursive traversal.
The representation error has public direct-list/opaque-member RED→GREEN; mixed
representations and malformed rows retain refusal; no expected answer/query input.
Generic instructions now clarify qualified-order precedence,recursive traversal,
containing scopes and minimal direct values. Their model effect is unverified.
409 portable tests/11skipped/0fail plus focused malformed-row control pass;
independent scoped review114tests/0blockers. No new Rust changes/check claims.

A distinct fixed19-case pilot (previous12 plus all7 full68 failures) is RUNNING,
acceptance SHA2563c92483e0ea0a11b767925693ddec7940213539e6270258bbd9e2f89032986a7.
Same model/schema256+256,shared60s,outer600s,zero retries,unchanged truth.
Require19/19 strict/source/proof,ordered2/2,complete38 calls before considering
another full68. Full-goal extraction role20typed16/20,names18/20,C1/C2 and external
D2/B6 inputs remain open; this reader slice cannot close them.


### Fixed19 follow-up terminal:18/19 FAIL; no activation

The source-layout adapter repair has controlled archived68 replay61→62,zero lost
prior61 successes,zero new model calls. Plain-list members preserve direct order;
wrapped rows retain row order; mixed representations refuse rather than select
one convenient occurrence. This is component evidence, not model qualification.

Sole registered native19 pilot TERMINAL: strict18/19,value/source/proof19/19,
ordered2/2,38/38 actual requests successful,zero faults/missing/retries,worker
reaped. Outer161.517s,request median3.013s/p957.928s,28172prompt/1283completion
tokens. Normal/optimized frozen replay identical. All7 preceding full68 failures
strictly pass; one previous pilot success is lost:range-count incorrectly chooses
descendants. Its correct numeric value does not rescue the wrong intent. Candidate
REJECTED; no new full68/full7/C1/C2. Evidence:
evals/longmemeval_v2/results/2026-11-28-member-layout-selector-pilot.

Remaining implementation/acceptance sequence:
1. Establish an unambiguous generic distinction between default shallow semantic
   membership,literal children and explicit recursive depth-first traversal.
   Keep source-free semantic choice separate from source-only representation.
   Do not override choices from questions,task IDs,expected answers or gold.
2. Preserve count-with-correct-value/wrong-traversal refusal and nested recursive
   positives through public execute/classify/capture/replay seams. Review the
   contract before a distinct registration; do not retry either failed candidate.
3. Only a complete fixed19 strict/source/proof/ordered pass with zero faults admits
   full68. Full68 still requires all68,original49 no-loss and complete136 requests.
4. Only then evaluate frozen full7,including requested final format/count wording
   and false-premise refusal,then agent workflow/C1; keep C2 NO_GO until qualified.
5. Extraction role20typed16/20,names18/20 and external D2/B6 inputs remain open.

No overall completion/no-regression/independent-benefit claim. These are observed
residual failures,not missing credentials or transport/LM Studio dependencies.


### 29-Nov V9 pilot PASS19/19; full68RUNNING

V9 exposes explicit traversal names without changing58 canonical meanings. Public
new-wire RED→GREEN,411portable tests/11skipped/0fail plus2addedfocusedcontrols;
independent50-test/exhaustive58-choice review,0blockers. Canonical oracle unchanged.
One startup failed before any model call because old temporary environment lost
pyvenv.cfg/mlx_lm; retained0/19scheduledoutcomes,38missingrequests,notmodelaccuracy.
A separately registered recovery copies all packet/module/model bytes and budgets,
restores knownPython3.15.2/MLX0.32.4/MLX-LM0.32.2,and records all44packages. Full old
transitive equality unavailable; no causal/environment-isolated comparison claim.

Actual recovery PASS19/19 strict/value/source/proof,ordered2/2,38/38calls successful,
zero faults/missing/retries,worker reaped. Outer160.815s,requestmedian2.989s/p957.862s,
28342prompt/1330completiontokens. Normal/optimized archived replay agrees. Both
ordinary shallow count and explicit recursive traversal pass; all12 originalpilot
and all7 added failures pass. Pilot alone still cannot activate full7/C1/C2.
Evidence:evals/longmemeval_v2/results/2026-11-29-explicit-traversal-env-recovery.

Full68V9 preregistered and RUNNING,acceptanceSHA256
7179e1348fac5a8d24586148a2866adf88d74f1b1c4420b432a2b5bda8a46bde.
Same passing-pilotruntime/model/environment,unchanged68source/questions/gold,
original49no-loss,136requests,shared60s/case,original1800souter,0retries.
Preflight68/twoordered/0modelcalls passes. No result or no-regression inferred yet.
Evidence:evals/longmemeval_v2/results/2026-11-29-explicit-traversal-qualification.
Original extraction/C1/C2/D2/B6 obligations remain separately open.


### 29-Nov final terminal and remaining gate ownership

Full68V9 finished once: strict64/68,value/source/proof68/68,ordered2/2,136/136
successful requests,0missing/faults/retries,worker reaped. Four original49 successes
lost:item-v3-neighbor,item-v3-repeated-groups,item-v3-repeated-anchor,item-v3-clipped.
All four select next_button instead of adjacent_button; correct returned values do
not qualify incorrect intent. Outer558.848s,requestmedian3.504s/p957.322s;
93868prompt/4948completiontokens. Normal/optimized archived replay identical.
All seven preceding v8full68 failures now pass,but four regressions invalidate
promotion. Do not call value68/68 a reader pass or repeat this candidate untilgreen.
Evidence:evals/longmemeval_v2/results/2026-11-29-explicit-traversal-qualification.

A separate evaluator false positive is now repaired prospectively: actual raw
selection must match complete registered semantic_selections when present,even if
literalchildren and semanticmembers resolve to the same canonicalchildren/answer.
Public RED→GREEN;validpositive/incompleteannotationrefusal;416portabletests,
11skipped,0fail;independent87focusedtests/12malformedadversaries,0blockers.
Missing metadata is None,explicitly unmeasured rather than a false semantic pass.
No answer/query gold reaches execution; old archives/grades unchanged. Evidence:
evals/longmemeval_v2/results/2026-11-29-raw-semantic-selection-repair.

Full7 source-only preparation independently verifies30items/9quotes,prospective
37query variants with reviewed same-parent aliases. Original exactspan5/7 and
alternative sufficiency7/7 remain distinct. It is not a participant score. Full7
original-task completion additionally requires an actual observed generic
presentation phase(boxed/comma-list/English-word),conjunctive source/proof and raw
selection acceptance,complete phase schedules and shared finite deadlines.
Evidence:evals/longmemeval_v2/results/2026-11-29-full-history-registration-audit.

Remaining work in order,without more tuning of these failed registrations:
1. Reconsider the reader's semantic-selection boundary as a distinct participant
   capability. Four explicit immediate-button requests are still interpreted as
   filtered next-button search. Do not patch memory retrieval,inject expected
   operators,add task-ID rules or weaken strict intent to hide this reader error.
   Any materially different participant/protocol requires a source-free contract,
   counterfactuals covering immediate-target-role versus explicit among-role order
   and shallow versus recursive membership,both positive and negative,then a fresh
   preregistered local qualification. A chosen model's correct semantics cannot be
   guaranteed by finite JSON grammar or by the19/19pilot.
2. Implement/verify original-task presentation as an observed general phase,not
   evaluator-generated answers:question+executedvalue/sources only,no gold;exact
   response binding,21scheduledcalls for7three-phase cases,shared60s/case,finite
   outerwatchdog,0retries. Controlled tests must reject correct guesses after wrong
   queries,UNKNOWN-as-refusal,missingboxes,extra/reorderedlistmembers,numericcount
   where words were requested,and reused/failed/truncated renderer replies.
3. Only a genuinely passing complete68/no-loss gate plus these public workflow
   controls admits full7. Then qualify fresh C1 autonomous families before C2
   independent pilot/power/confirmation. C2 remains NO_GO; no positive benefit
   result is assumed or promised.
4. Extraction's original20 remains typed16/20,names18/20. Review ambiguous source
   roles/reference scoring eligibility before more candidate changes;preserve raw
   candidates,admission,resolve,own-source links and no-loss controls separately.
5. D2/B6 still need approved retained old-data clone and matched deployed-version
   identities/windows. Do not invent production metrics or replace real old data
   with synthetic fixtures. Existing authorization does not supply these inputs.

Whole goal/plan NOT COMPLETE. No commit/release or new Rust changes in this slice.
No additional native capture is admitted from the failed68 result. All measured
inference in this continuation was local Apple Silicon; no LM Studio service.


###29-Nov retained-data scope correction
Original B6 reproduction/recovery-design task is complete, evidenced by historical-legacy-evidence-2026-11-24/receipt.json and the checked historical-memory implementation plan. Retained local corpus data/eval-snapshots/full-history-2026-11-27/store exists (six files,5565804153recorded bytes,stat-only verified). Production D2 observation was collected on25Nov; attested matched comparison and production historical-row inventory remain separate unchecked tasks. Earlier blanket references to missing D2/B6 inputs conflate these obligations. See corrected full-goal matrix; do not ask the user to find previously catalogued artifacts.

V14 terminal: full68PASS68/68 without losses; original7FAIL4/7 both original/extended truth,source7/7,proof5/7,21/21successful requests. V15 replaces reconstructed optional scope fields with observed source-derived region IDs; deterministic qualification/review underway, no model score yet. Historical v14 artifacts remain sealed.
