use anyhow::{Context, Result, bail};
use camino::Utf8Path;
use ih_core::{Command, Direction, EngineHandle, PreparedProject, Snapshot};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [data, open, id, actions @ ..] = args.as_slice() else {
        bail!("Uso: ih-cli <carpeta FreeShow> open <id de proyecto> [next|prev|snapshot ...]");
    };
    anyhow::ensure!(open == "open", "el primer comando debe ser open");
    let project = PreparedProject::open(Utf8Path::new(data), id)
        .with_context(|| format!("no se pudo abrir el proyecto {id}"))?;
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    runtime.block_on(async {
        let motor = EngineHandle::spawn();
        motor.try_send(Command::OpenProject(project))?;
        print_snapshot(snapshot(&motor).await?);
        for action in actions {
            match action.as_str() {
                "next" => motor.try_send(Command::Advance(Direction::Next))?,
                "prev" => motor.try_send(Command::Advance(Direction::Previous))?,
                "snapshot" => {}
                action => bail!("comando desconocido: {action}"),
            }
            print_snapshot(snapshot(&motor).await?);
        }
        Ok(())
    })
}

async fn snapshot(motor: &EngineHandle) -> Result<Snapshot> {
    let (reply, result) = tokio::sync::oneshot::channel();
    motor.try_send(Command::RequestSnapshot { reply })?;
    Ok(result.await?)
}

fn print_snapshot(snapshot: Snapshot) {
    let project = snapshot.project_id.as_deref().unwrap_or("-");
    if let Some(cue) = snapshot.cue {
        if let Some(slide) = cue.slide {
            println!("{project}\t{}\t{}", cue.item_id, slide.id);
            for line in slide.lines {
                println!("{line}");
            }
        } else {
            println!("{project}\t{}\t[{}]", cue.item_id, cue.kind);
        }
    } else {
        println!("{project}\t[sin ítems]");
    }
}
