use std::sync::Arc;

use core_model::{
    CoverStyle, InMemoryNotebookStore, Notebook, NotebookId, PageNumber, StrokePoint,
};
use core_vm::{
    BookAnimationState, EraserMode, GhostingResolver, LibraryCommand, LibraryViewModel,
    NotebookCommand, ToolKind,
};

fn p(n: usize) -> PageNumber {
    PageNumber::new(n).expect("valid 1-indexed page")
}

#[test]
fn pagination_is_one_indexed_and_auto_creates_pairs_on_next_spread() {
    let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
        NotebookId::new("nb-1"),
        "Diário de Estudos",
        CoverStyle::default(),
    )]));
    let lib = LibraryViewModel::new(store).unwrap();
    let mut vm = lib.open_notebook(&NotebookId::new("nb-1")).unwrap();

    assert_eq!(vm.active_spread(), (p(1), p(2)));
    assert_eq!(vm.notebook().page_count(), 2);

    // Avançar além do fim cria automaticamente o par (3, 4)
    vm.dispatch(NotebookCommand::NextSpread).unwrap();
    assert_eq!(vm.active_spread(), (p(3), p(4)));
    assert_eq!(vm.notebook().page_count(), 4);

    // Avançar novamente cria o par (5, 6)
    vm.dispatch(NotebookCommand::NextSpread).unwrap();
    assert_eq!(vm.active_spread(), (p(5), p(6)));
    assert_eq!(vm.notebook().page_count(), 6);

    // Voltar retorna para (3, 4) e (1, 2), parando em (1, 2)
    vm.dispatch(NotebookCommand::PreviousSpread).unwrap();
    assert_eq!(vm.active_spread(), (p(3), p(4)));
    vm.dispatch(NotebookCommand::PreviousSpread).unwrap();
    assert_eq!(vm.active_spread(), (p(1), p(2)));
    vm.dispatch(NotebookCommand::PreviousSpread).unwrap();
    assert_eq!(vm.active_spread(), (p(1), p(2)));
}

#[test]
fn editing_updates_last_edited_page_and_reopens_there() {
    let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
        NotebookId::new("nb-1"),
        "Caderno de Cálculo",
        CoverStyle::default(),
    )]));
    let mut lib = LibraryViewModel::new(Arc::clone(&store) as _).unwrap();
    let mut vm = lib.open_notebook(&NotebookId::new("nb-1")).unwrap();

    // Avança para (3, 4) e edita a página 4
    vm.dispatch(NotebookCommand::NextSpread).unwrap();
    vm.dispatch(NotebookCommand::CommitStroke {
        page: p(4),
        points: vec![
            StrokePoint {
                x: 10.0,
                y: 20.0,
                pressure: 1.0,
            },
            StrokePoint {
                x: 30.0,
                y: 40.0,
                pressure: 0.9,
            },
        ],
    })
    .unwrap();
    assert_eq!(vm.notebook().last_edited_page, p(4));

    // Guarda e sincroniza com a estante
    vm.dispatch(NotebookCommand::Save).unwrap();
    lib.dispatch(LibraryCommand::Reload).unwrap();

    // Ao reabrir, traz à frente e abre diretamente no par (3, 4)
    let reopened = lib.open_notebook(&NotebookId::new("nb-1")).unwrap();
    assert_eq!(reopened.active_spread(), (p(3), p(4)));
    assert_eq!(
        reopened.animation(),
        BookAnimationState::Opening { progress: 0.0 }
    );
}

#[test]
fn ghosting_resolver_shows_page_2_behind_3_and_page_5_behind_4() {
    let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
        NotebookId::new("nb-1"),
        "Caderno Realista",
        CoverStyle::default(),
    )]));
    let lib = LibraryViewModel::new(store).unwrap();
    let mut vm = lib.open_notebook(&NotebookId::new("nb-1")).unwrap();

    // Escreve na página 2 e na página 5
    vm.dispatch(NotebookCommand::CommitStroke {
        page: p(2),
        points: vec![StrokePoint {
            x: 50.0,
            y: 50.0,
            pressure: 1.0,
        }],
    })
    .unwrap();
    vm.dispatch(NotebookCommand::JumpToPage(p(5))).unwrap();
    vm.dispatch(NotebookCommand::AddTextBox {
        page: p(5),
        x: 20.0,
        y: 30.0,
        width: 200.0,
        content: "Nota no verso".into(),
    })
    .unwrap();

    // Página 1 não tem verso anterior
    assert!(GhostingResolver::resolve(vm.notebook(), p(1)).is_none());

    // Página 3 vê rasto da página 2
    let behind_3 = GhostingResolver::resolve(vm.notebook(), p(3)).expect("ghosting from page 2");
    assert_eq!(behind_3.source_page.number, p(2));
    assert!(behind_3.mirror_horizontal);

    // Página 4 vê rasto da página 5
    let behind_4 = GhostingResolver::resolve(vm.notebook(), p(4)).expect("ghosting from page 5");
    assert_eq!(behind_4.source_page.number, p(5));

    // Desativar ghosting oculta o efeito
    vm.dispatch(NotebookCommand::SetGhostingEnabled(false))
        .unwrap();
    assert!(GhostingResolver::resolve(vm.notebook(), p(3)).is_none());
    assert!(GhostingResolver::resolve(vm.notebook(), p(4)).is_none());
}

#[test]
fn undo_redo_works_for_pen_eraser_and_text() {
    let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
        NotebookId::new("nb-1"),
        "Notas",
        CoverStyle::default(),
    )]));
    let lib = LibraryViewModel::new(store).unwrap();
    let mut vm = lib.open_notebook(&NotebookId::new("nb-1")).unwrap();

    // Caneta
    vm.dispatch(NotebookCommand::CommitStroke {
        page: p(1),
        points: vec![StrokePoint {
            x: 100.0,
            y: 100.0,
            pressure: 1.0,
        }],
    })
    .unwrap();
    assert_eq!(vm.notebook().page(p(1)).unwrap().layers.strokes.len(), 1);

    // Borracha apaga o traço
    vm.dispatch(NotebookCommand::SelectTool(ToolKind::Eraser {
        radius: 15.0,
        mode: EraserMode::WholeStroke,
    }))
    .unwrap();
    vm.dispatch(NotebookCommand::EraseAt {
        page: p(1),
        x: 102.0,
        y: 102.0,
    })
    .unwrap();
    assert_eq!(vm.notebook().page(p(1)).unwrap().layers.strokes.len(), 0);

    // Undo restaura o traço apagado
    vm.dispatch(NotebookCommand::Undo).unwrap();
    assert_eq!(vm.notebook().page(p(1)).unwrap().layers.strokes.len(), 1);

    // Texto com fonte do sistema e idade do papel
    vm.dispatch(NotebookCommand::SelectTool(ToolKind::Text {
        font_size: 18.0,
        color: core_model::ColorRgba::rgb(20, 20, 20),
        font_family: Some("Georgia".into()),
        bold: true,
        underline: true,
        strikethrough: false,
    }))
    .unwrap();
    vm.dispatch(NotebookCommand::AddTextBox {
        page: p(1),
        x: 40.0,
        y: 60.0,
        width: 220.0,
        content: "Texto com fonte do sistema".into(),
    })
    .unwrap();
    assert_eq!(
        vm.notebook().page(p(1)).unwrap().layers.text_blocks[0]
            .font_family
            .as_deref(),
        Some("Georgia")
    );

    vm.dispatch(NotebookCommand::SetPaperAge(0.9)).unwrap();
    assert!((vm.notebook().paper_style.paper_age - 0.9).abs() < 1e-5);
}
