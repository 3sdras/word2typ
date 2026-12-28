'use strict';

const { invoke } = window.__TAURI__.core;
const tauri = window.__TAURI__;

const $ = (id) => document.getElementById(id);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

const BASE_W = 700; // largura CSS da página a 100% de zoom
const META_CAMPOS = ['titulo', 'subtitulo', 'autor', 'instituicao', 'faculdade', 'programa', 'local', 'ano',
  'orientador', 'coorientador', 'natureza', 'objetivo', 'rotulo_orientador', 'rotulo_coorientador'];
const META_PERSISTE = ['instituicao', 'faculdade', 'programa', 'local', 'orientador', 'coorientador',
  'rotulo_orientador', 'rotulo_coorientador'];
const NIVEIS = {
  conservador: 'Só cria caixas quando o texto deixa a intenção muito clara.',
  equilibrado: 'Cria caixas em casos claros e prováveis. Recomendado.',
  generoso: 'Sugere caixas sempre que houver indício, mesmo incerto.',
};
const ROTULOS = { atencao: 'atenção', demonstracao: 'demonstração', definicao: 'definição' };
const FUNCOES_COR = ['nota', 'dica', 'atencao', 'destaque'];

const state = {
  pandoc: undefined,
  arquivo: null,
  pasta: null,
  doc: 'didatico', // ou 'academico'
  saida: 'abnt', // do acadêmico: 'abnt' (PDF) ou 'word'
  get modo() { return this.doc === 'didatico' ? 'ferrmat' : this.saida; },
  nivel: 'equilibrado',
  tipo: 'tcc',
  fonte: '',
  fontes: [],
  meta: Object.fromEntries(META_CAMPOS.map((k) => [k, ''])),
  coautores: [], // autores além do primeiro, um por campo
  convertendo: false,
  resultado: null,
  resultadoWord: null, // { entrada, docx, relatorio }
  resModo: null,
  sugestoes: [],
  escolhas: {},
  relatorio: [], // { nivel, texto, itens }
  avisos: [], // do compilador Typst
  paginas: 0,
  erro: null,
  aba: 'previa',
  zoom: 1,
  codigoOriginal: '',
  sobrescrito: false,
  geracao: 0, // incrementa a cada (re)compilação para descartar respostas antigas
};

/* ---------- utilidades ---------- */

function h(tag, attrs = {}, ...filhos) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v);
  }
  for (const f of filhos) if (f != null) el.append(f);
  return el;
}

const nomeArquivo = (c) => c.split(/[\\/]/).pop();
const pastaDe = (c) => { const i = Math.max(c.lastIndexOf('/'), c.lastIndexOf('\\')); return i > 0 ? c.slice(0, i) : ''; };
const semAcento = (s) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
const msgErro = (e) => (typeof e === 'string' ? e : (e && e.message) || JSON.stringify(e));

function mostrarErro(e) { state.erro = msgErro(e); renderErro(); }

async function tentar(fn) {
  try { await fn(); } catch (e) { mostrarErro(e); }
}

/* ---------- renderização ---------- */

function renderPandoc() {
  $('pandoc-versao').textContent = state.pandoc ? state.pandoc : '';
  $('banner-pandoc').hidden = state.pandoc !== null;
}

function renderArquivo() {
  const tem = !!state.arquivo;
  $('dz-texto').hidden = tem;
  $('dz-arquivo').hidden = !tem;
  $('dropzone').classList.toggle('tem', tem);
  if (tem) {
    $('dz-nome').textContent = nomeArquivo(state.arquivo);
    $('dz-pasta').textContent = pastaDe(state.arquivo);
  }
  $('saida-texto').textContent = state.pasta || '(ao lado do arquivo)';
  $('saida-texto').title = state.pasta || '';
  $('btn-saida-reset').hidden = !state.pasta;
}

function metaVisivel(campo) {
  campo = campo.replace(/^rotulo_/, '');
  if ((campo === 'orientador' || campo === 'coorientador') && ['relatorio', 'artigo'].includes(state.tipo)) return false;
  if ((campo === 'natureza' || campo === 'objetivo') && state.tipo === 'artigo') return false;
  return true;
}

function renderFormato() {
  $$('[data-doc]').forEach((b) => b.setAttribute('aria-checked', String(b.dataset.doc === state.doc)));
  $$('[data-saida]').forEach((b) => b.setAttribute('aria-checked', String(b.dataset.saida === state.saida)));
  $$('.segmented button').forEach((b) => b.setAttribute('aria-checked', String(b.dataset.nivel === state.nivel)));
  $('nivel-explica').textContent = NIVEIS[state.nivel];
  $('sec-ferrmat').hidden = state.modo !== 'ferrmat';
  const academico = state.doc === 'academico';
  $('campo-tipo').hidden = $('sec-saida').hidden = $('sec-abnt').hidden = !academico;
  $('f-fonte').hidden = $('meta-details').hidden = state.modo === 'word';
  $('f-fonte-word').hidden = state.modo !== 'word';
  $$('[data-meta]').forEach((el) => { el.hidden = !metaVisivel(el.dataset.meta); });
}

function renderBotao() {
  const b = $('btn-converter');
  b.disabled = state.convertendo || !state.arquivo || (state.modo !== 'word' && !state.pandoc);
  $('btn-converter').querySelector('.spinner').hidden = !state.convertendo;
  $('btn-converter-texto').textContent = state.convertendo ? 'Convertendo…' : state.modo === 'word' ? 'Gerar novo Word' : 'Converter';
}

function renderErro() {
  $('erro').hidden = !state.erro;
  $('erro-texto').textContent = state.erro || '';
}

function renderResultado() {
  const r = state.resultado;
  const w = state.resultadoWord;
  $('vazio').hidden = !!(r || w);
  $('resultado-word').hidden = !w;
  $('resultado').hidden = !r || !!w;
  if (w) {
    $('word-nome').textContent = nomeArquivo(w.docx);
    $('word-pasta').textContent = pastaDe(w.docx);
    montarRelatorio($('word-relatorio'), w.relatorio);
    $('btn-word-pdf').disabled = state.convertendo || !state.pandoc;
    return;
  }
  if (!r) return;
  const n = state.paginas;
  $('res-status').textContent = `${nomeArquivo(r.typ)} · ${n} ${n === 1 ? 'página' : 'páginas'}`;
  $('btn-abrir-pdf').disabled = !r.pdf;
  $('btn-abrir-typ').disabled = false;
  $('btn-mostrar').disabled = false;
  renderAbas();
}

function renderAbas() {
  const nCaixas = state.resModo === 'ferrmat' ? state.sugestoes.length : 0;
  const rot = { previa: 'Prévia', caixas: 'Caixas', codigo: 'Código', avisos: 'Relatório' };
  for (const k of Object.keys(rot)) {
    const tab = $('tab-' + k);
    tab.setAttribute('aria-selected', String(state.aba === k));
    tab.textContent = k === 'caixas' && nCaixas ? `Caixas (${nCaixas})` : rot[k];
    const n = state.relatorio.filter((a) => a.nivel === 'corrigir').length;
    if (k === 'avisos' && n) tab.append(h('span', { class: 'count' }, String(n)));
    $('painel-' + k).hidden = state.aba !== k;
  }
}

function funcaoInfo(f) {
  const chave = semAcento(String(f));
  return { rotulo: ROTULOS[chave] || chave, classe: FUNCOES_COR.includes(chave) ? chave : '' };
}

function renderCaixas() {
  const lista = $('caixas-lista');
  lista.replaceChildren();
  const ferrmat = state.resModo === 'ferrmat';
  $('caixas-barra').hidden = !ferrmat;
  if (!ferrmat) { lista.append(h('div', { class: 'empty-note' }, 'As caixas só existem no modo Ferrmat.')); return; }
  if (!state.sugestoes.length) { lista.append(h('div', { class: 'empty-note' }, 'Nenhuma caixa sugerida para este documento.')); return; }
  for (const s of state.sugestoes) {
    const f = funcaoInfo(s.funcao);
    const cb = h('input', { type: 'checkbox', id: 'sug-' + s.id });
    cb.checked = !!state.escolhas[s.id];
    cb.addEventListener('change', () => { state.escolhas[s.id] = cb.checked; });
    const conf = semAcento(s.confianca) === 'alta' ? 'alta' : 'média';
    lista.append(h('div', { class: 'sug' }, cb,
      h('label', { class: 'sug-corpo', for: 'sug-' + s.id },
        h('div', { class: 'sug-topo' },
          h('span', { class: `badge ${f.classe}` }, f.rotulo),
          s.titulo ? h('span', { class: 'sug-titulo' }, s.titulo) : null),
        h('div', { class: 'sug-trecho' }, s.trecho),
        h('div', { class: 'small muted' }, `confiança ${conf} · ${s.motivo}`))));
  }
}

const GRUPOS = [['corrigir', 'Corrija antes de entregar'], ['conferir', 'Confira'], ['feito', 'O que foi feito']];
const ITENS_A_VISTA = 6;

function montarRelatorio(alvo, achados) {
  const lista = (itens) => h('ul', {}, ...itens.map((i) => h('li', {}, i)));
  const grupos = GRUPOS.map(([nivel, titulo]) => [nivel, titulo, achados.filter((a) => a.nivel === nivel)]).filter((g) => g[2].length);
  const n = (nivel) => achados.filter((a) => a.nivel === nivel).length;
  alvo.className = 'rel';
  alvo.replaceChildren(
    h('p', { class: 'rel-resumo' }, n('corrigir') + n('conferir') ? `${n('corrigir')} a corrigir · ${n('conferir')} a conferir` : 'Nada a corrigir ou conferir.'),
    h('p', { class: 'small muted' }, 'Feito por regras, sem inteligência artificial. Pode errar ou deixar passar algo: a decisão é sua.'),
    ...grupos.flatMap(([nivel, titulo, deste]) => [
      h('h3', {}, titulo),
      ...deste.map((a) => h('div', { class: `aviso ${nivel}` }, a.texto,
        a.itens.length ? lista(a.itens.slice(0, ITENS_A_VISTA)) : null,
        a.itens.length > ITENS_A_VISTA
          ? h('details', {}, h('summary', {}, `Mostrar mais ${a.itens.length - ITENS_A_VISTA}`), lista(a.itens.slice(ITENS_A_VISTA)))
          : null)),
    ]));
}

function renderAvisos() {
  if (state.resModo === 'ferrmat' && !state.relatorio.length && !state.avisos.length) {
    $('avisos-lista').replaceChildren(h('div', { class: 'empty-note' }, 'A conversão não deu avisos. A conferência das normas só é feita em trabalho acadêmico.'));
    return;
  }
  montarRelatorio($('avisos-lista'), [...state.relatorio, ...state.avisos.map((texto) => ({ nivel: 'conferir', texto, itens: [] }))]);
}

function codigoModificado() { return $('codigo').value !== state.codigoOriginal; }

function renderCodigoInfo() {
  const mod = codigoModificado();
  const linhas = $('codigo').value ? $('codigo').value.split('\n').length : 0;
  $('codigo-info').textContent = `${linhas} ${linhas === 1 ? 'linha' : 'linhas'}`;
  $('codigo-mod').hidden = !mod;
  $('codigo-salvar').disabled = !mod || state.convertendo;
  $('codigo-descartar').disabled = !mod;
  $('codigo-aviso').hidden = !state.sobrescrito;
}

function render() {
  renderPandoc(); renderArquivo(); renderFormato(); renderBotao(); renderErro();
  renderResultado(); renderCaixas(); renderAvisos(); renderCodigoInfo();
}

/* ---------- prévia ---------- */

const cachePaginas = new Map(); // "n@escala" -> Promise<string>
let observador = null;
let zoomTimer = null;

const escalaAtual = () => Math.min(4, 1.5 * Math.max(1, state.zoom));

function pedirPagina(n, escala) {
  const chave = `${n}@${escala}`;
  if (!cachePaginas.has(chave)) {
    if (cachePaginas.size > 80) cachePaginas.delete(cachePaginas.keys().next().value);
    const p = invoke('pagina', { n, escala });
    p.catch(() => cachePaginas.delete(chave));
    cachePaginas.set(chave, p);
  }
  return cachePaginas.get(chave);
}

async function carregarPagina(caixa) {
  const n = Number(caixa.dataset.n);
  const escala = escalaAtual();
  if (caixa.dataset.escala === String(escala)) return;
  caixa.dataset.escala = String(escala);
  const ger = state.geracao;
  if (!caixa.querySelector('img')) caixa.classList.add('carregando');
  try {
    const url = await pedirPagina(n, escala);
    if (ger !== state.geracao) return;
    let img = caixa.querySelector('img');
    if (!img) { img = h('img', { alt: `Página ${n + 1}`, draggable: 'false' }); caixa.append(img); }
    img.src = url;
  } catch (e) {
    if (ger === state.geracao) { delete caixa.dataset.escala; mostrarErro(e); }
  } finally {
    caixa.classList.remove('carregando');
  }
}

function montarPaginas() {
  state.geracao++;
  cachePaginas.clear();
  if (observador) observador.disconnect();
  const cont = $('paginas');
  cont.replaceChildren();
  observador = new IntersectionObserver((entradas) => {
    for (const e of entradas) if (e.isIntersecting) carregarPagina(e.target);
  }, { root: cont, rootMargin: '600px 0px' });
  for (let i = 0; i < state.paginas; i++) {
    const caixa = h('div', { class: 'pagina-caixa', 'data-n': String(i) });
    cont.append(h('div', { class: 'pagina' }, caixa,
      h('div', { class: 'pagina-rotulo' }, `Página ${i + 1} de ${state.paginas}`)));
    observador.observe(caixa);
  }
  cont.scrollTop = 0;
  aplicarZoom(false);
}

function aplicarZoom(recarregar = true) {
  state.zoom = Math.min(3, Math.max(0.25, state.zoom));
  $('paginas').style.setProperty('--pw', `${Math.round(BASE_W * state.zoom)}px`);
  $('zoom-pct').textContent = `${Math.round(state.zoom * 100)}%`;
  if (!recarregar || !observador) return;
  // Reobservar dispara o callback para as páginas visíveis; carregarPagina ignora as que já têm a escala certa.
  clearTimeout(zoomTimer);
  zoomTimer = setTimeout(() => {
    const caixas = $$('.pagina-caixa', $('paginas'));
    observador.disconnect();
    caixas.forEach((c) => observador.observe(c));
  }, 250);
}

function ajustarLargura() {
  const util = $('paginas').clientWidth - 48 - 8; // padding + margem para barra de rolagem
  state.zoom = util / BASE_W;
  aplicarZoom();
}

/* ---------- conversão ---------- */

function montarMeta() {
  const meta = {};
  for (const k of META_CAMPOS) {
    const v = String(state.meta[k] ?? '').trim();
    if (state.modo !== 'abnt' || !metaVisivel(k) || !v) meta[k] = null;
    else if (k === 'ano') { const a = parseInt(v, 10); meta[k] = Number.isFinite(a) ? a : null; }
    else meta[k] = v;
  }
  meta.autores = state.modo === 'abnt' ? state.coautores.map((a) => a.trim()).filter(Boolean) : [];
  return meta;
}

function renderCoautores() {
  const caixa = $('coautores');
  caixa.replaceChildren(...state.coautores.map((nome, i) => {
    const input = h('input', { type: 'text', 'aria-label': `Autor(a) ${i + 2}` });
    input.value = nome;
    input.addEventListener('input', (e) => { state.coautores[i] = e.target.value; });
    const remover = h('button', { type: 'button', class: 'btn btn-small', 'aria-label': `Remover autor(a) ${i + 2}` }, 'Remover');
    remover.addEventListener('click', () => { state.coautores.splice(i, 1); renderCoautores(); });
    return h('div', { class: 'coautor' }, input, remover);
  }));
}

async function carregarCodigo() {
  const texto = await invoke('ler_texto', { caminho: state.resultado.typ });
  $('codigo').value = texto;
  state.codigoOriginal = texto;
  renderCodigoInfo();
}

function aplicarResultadoCompilacao(avisos, paginas) {
  state.avisos = avisos || [];
  state.paginas = paginas;
  montarPaginas();
  renderResultado(); renderAvisos();
}

async function converter(escolhas) {
  if (!state.arquivo || state.convertendo || !state.pandoc) return;
  state.erro = null;
  state.sobrescrito = codigoModificado();
  state.convertendo = true;
  render();
  try {
    const r = await invoke('converter', {
      pedido: {
        entrada: state.arquivo,
        pastaSaida: state.pasta,
        modo: state.modo,
        nivel: state.nivel,
        escolhas: escolhas || state.escolhas,
        tipo: state.tipo,
        fonte: state.fonte,
        meta: montarMeta(),
      },
    });
    state.resultado = r;
    state.resultadoWord = null;
    $('btn-abrir-obs').disabled = !r.observacoes;
    state.resModo = state.modo;
    state.sugestoes = r.sugestoes || [];
    for (const s of state.sugestoes) if (!(s.id in state.escolhas)) state.escolhas[s.id] = !!s.aceita;
    await carregarCodigo();
    state.relatorio = r.relatorio;
    // O relatório aparece primeiro, se houver o que dizer; ao aplicar caixas, não.
    if (!escolhas) state.aba = r.relatorio.length || r.avisos.length ? 'avisos' : 'previa';
    aplicarResultadoCompilacao(r.avisos, r.paginas);
    renderCaixas();
  } catch (e) {
    mostrarErro(e);
  } finally {
    state.convertendo = false;
    render();
  }
}

async function converterWord() {
  if (!state.arquivo || state.convertendo) return;
  state.erro = null;
  state.convertendo = true;
  render();
  const entrada = state.arquivo;
  try {
    const r = await invoke('converter_word', { entrada, pasta: state.pasta, fonte: $('f-fonte-word').value, tipo: state.tipo });
    state.resultadoWord = { entrada, ...r };
    $('resultado-word').scrollTop = 0;
  } catch (e) {
    mostrarErro(e);
  } finally {
    state.convertendo = false;
    render();
  }
}

/** Do resultado em Word para o PDF: mesmo arquivo original, modo ABNT. */
async function verEmPdf() {
  const { entrada } = state.resultadoWord;
  if (state.arquivo !== entrada) selecionarArquivo(entrada);
  state.doc = 'academico';
  state.saida = 'abnt';
  state.escolhas = {};
  await converter();
  if (!state.resultadoWord) { state.aba = 'previa'; renderAbas(); } // quem clicou quer ver o PDF
}

async function salvarERecompilar() {
  if (!state.resultado || !codigoModificado() || state.convertendo) return;
  state.erro = null;
  renderErro();
  const texto = $('codigo').value;
  $('codigo-salvar').disabled = true;
  try {
    const r = await invoke('salvar_e_recompilar', { caminho: state.resultado.typ, texto });
    state.codigoOriginal = texto;
    state.sobrescrito = false;
    aplicarResultadoCompilacao(r.avisos, r.paginas);
  } catch (e) {
    mostrarErro(e);
  }
  renderCodigoInfo();
}

/* ---------- arquivo ---------- */

function selecionarArquivo(caminho) {
  state.arquivo = caminho;
  state.escolhas = {};
  state.sugestoes = [];
  state.erro = null;
  renderArquivo(); renderBotao(); renderErro();
}

async function escolherArquivo() {
  await tentar(async () => {
    const c = await tauri.dialog.open({ multiple: false, filters: [{ name: 'Word', extensions: ['docx'] }] });
    if (typeof c === 'string') selecionarArquivo(c);
  });
}

async function escolherPasta() {
  await tentar(async () => {
    const c = await tauri.dialog.open({ directory: true });
    if (typeof c === 'string') { state.pasta = c; renderArquivo(); }
  });
}

/* ---------- metadados e persistência ---------- */

function carregarPersistidos() {
  let salvo = {};
  try { salvo = JSON.parse(localStorage.getItem('word2typ.meta') || '{}'); } catch (_) { /* ignora */ }
  for (const k of META_PERSISTE) if (typeof salvo[k] === 'string') state.meta[k] = salvo[k];
  for (const k of META_CAMPOS) $('m-' + k).value = state.meta[k];
}

function persistirMeta() {
  const o = {};
  for (const k of META_PERSISTE) o[k] = state.meta[k];
  try { localStorage.setItem('word2typ.meta', JSON.stringify(o)); } catch (_) { /* ignora */ }
}

function preencherFontes(lista) {
  state.fontes = lista;
  const sel = $('f-fonte');
  sel.replaceChildren(...lista.map((f) => h('option', { value: f }, f)));
  state.fonte = ['Times New Roman', 'Arial', 'Liberation Serif'].find((f) => lista.includes(f)) || lista[0] || '';
  sel.value = state.fonte;
}

/* ---------- eventos ---------- */

function ligarEventos() {
  const dz = $('dropzone');
  dz.addEventListener('click', escolherArquivo);
  dz.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); escolherArquivo(); } });
  $('btn-saida').addEventListener('click', escolherPasta);
  $('btn-saida-reset').addEventListener('click', () => { state.pasta = null; renderArquivo(); });

  $$('.opt-card').forEach((b) => b.addEventListener('click', () => {
    if (b.dataset.doc) state.doc = b.dataset.doc;
    else state.saida = b.dataset.saida;
    state.escolhas = {}; // escolhas valem só para o modo/arquivo atuais
    renderFormato(); renderBotao();
  }));
  $$('.segmented button').forEach((b) => b.addEventListener('click', () => { state.nivel = b.dataset.nivel; renderFormato(); }));
  $('f-tipo').addEventListener('change', (e) => { state.tipo = e.target.value; renderFormato(); });
  $('f-fonte').addEventListener('change', (e) => { state.fonte = e.target.value; });

  for (const k of META_CAMPOS) {
    $('m-' + k).addEventListener('input', (e) => {
      state.meta[k] = e.target.value;
      if (META_PERSISTE.includes(k)) persistirMeta();
    });
  }

  $('btn-add-autor').addEventListener('click', () => {
    state.coautores.push('');
    renderCoautores();
    const campos = $('coautores').querySelectorAll('input');
    campos[campos.length - 1]?.focus();
  });

  $('btn-converter').addEventListener('click', () => (state.modo === 'word' ? converterWord() : converter()));
  $('btn-word-abrir').addEventListener('click', () => tentar(() => invoke('abrir', { caminho: state.resultadoWord.docx })));
  $('btn-word-mostrar').addEventListener('click', () => tentar(() => invoke('mostrar_na_pasta', { caminho: state.resultadoWord.docx })));
  $('btn-word-pdf').addEventListener('click', verEmPdf);
  $('erro-fechar').addEventListener('click', () => { state.erro = null; renderErro(); });

  $('btn-abrir-pdf').addEventListener('click', () => tentar(() => invoke('abrir', { caminho: state.resultado.pdf })));
  $('btn-abrir-typ').addEventListener('click', () => tentar(() => invoke('abrir', { caminho: state.resultado.typ })));
  $('btn-abrir-obs').addEventListener('click', () => tentar(() => invoke('abrir', { caminho: state.resultado.observacoes })));
  $('btn-mostrar').addEventListener('click', () => tentar(() => invoke('mostrar_na_pasta', { caminho: state.resultado.pasta || state.resultado.typ })));

  $$('.tabs button').forEach((b) => b.addEventListener('click', () => { state.aba = b.dataset.tab; renderAbas(); }));

  $('zoom-menos').addEventListener('click', () => { state.zoom -= 0.25; aplicarZoom(); });
  $('zoom-mais').addEventListener('click', () => { state.zoom += 0.25; aplicarZoom(); });
  $('zoom-ajustar').addEventListener('click', ajustarLargura);

  const marcar = (v) => () => { for (const s of state.sugestoes) state.escolhas[s.id] = v; renderCaixas(); };
  $('caixas-aceitar').addEventListener('click', marcar(true));
  $('caixas-recusar').addEventListener('click', marcar(false));
  $('caixas-aplicar').addEventListener('click', () => {
    const escolhas = {};
    for (const s of state.sugestoes) escolhas[s.id] = !!state.escolhas[s.id];
    state.escolhas = escolhas;
    converter(escolhas);
  });

  $('codigo').addEventListener('input', () => { state.sobrescrito = false; renderCodigoInfo(); });
  $('codigo').addEventListener('keydown', (e) => {
    if (e.key !== 'Tab' || e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    document.execCommand('insertText', false, '  ');
  });
  $('codigo-salvar').addEventListener('click', salvarERecompilar);
  $('codigo-descartar').addEventListener('click', () => { $('codigo').value = state.codigoOriginal; renderCodigoInfo(); });
  document.addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      if (state.aba === 'codigo') salvarERecompilar();
    }
  });

  // Arrastar e soltar (eventos do Tauri, pois o webview não expõe caminhos)
  tauri.event.listen('tauri://drag-enter', () => dz.classList.add('over'));
  tauri.event.listen('tauri://drag-leave', () => dz.classList.remove('over'));
  tauri.event.listen('tauri://drag-drop', (e) => {
    dz.classList.remove('over');
    const p = ((e.payload && e.payload.paths) || []).find((x) => /\.docx$/i.test(x));
    if (p) selecionarArquivo(p);
  });
}

/* ---------- inicialização ---------- */

// ---- Sobre ----
let sobreDados = null;

async function abrirSobre() {
  if (!sobreDados) {
    try { sobreDados = await invoke('sobre'); } catch (e) { mostrarErro(e); return; }
    $('sobre-versao').textContent = sobreDados.versao;
    const corpo = $('sobre-comp');
    corpo.replaceChildren(...sobreDados.componentes.map((c) => {
      const link = h('a', { href: '#' }, c.nome);
      link.addEventListener('click', (e) => { e.preventDefault(); invoke('abrir_url', { url: c.url }).catch(mostrarErro); });
      return h('tr', {}, h('td', {}, link), h('td', {}, c.versao || '—'), h('td', {}, c.licenca));
    }));
    const sel = $('sobre-sel');
    sel.replaceChildren(...sobreDados.textos.map((t, i) => h('option', { value: String(i) }, t.titulo)));
    sel.addEventListener('change', () => { $('sobre-texto').textContent = sobreDados.textos[+sel.value].texto; });
    $('sobre-texto').textContent = sobreDados.textos[0]?.texto ?? '';
  }
  $('dlg-sobre').showModal();
}

async function iniciar() {
  $('btn-sobre').addEventListener('click', abrirSobre);
  $('btn-sobre-fechar').addEventListener('click', () => $('dlg-sobre').close());
  carregarPersistidos();
  ligarEventos();
  render();

  try { state.pandoc = await invoke('versao_pandoc'); } catch (_) { state.pandoc = null; }
  renderPandoc(); renderBotao();

  try { preencherFontes(await invoke('fontes')); } catch (_) { /* seletor fica vazio */ }

  try {
    const inicial = await invoke('arquivo_inicial');
    if (inicial) {
      selecionarArquivo(inicial);
      converter();
    }
  } catch (e) { mostrarErro(e); }
}

iniciar();
