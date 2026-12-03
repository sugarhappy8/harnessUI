//! What tells two files of a repository apart when its page shows them under one name
//! (`local_cmd::repo_dto`). Known item D15: a page showed four files as
//! `diffusion_pytorch_model.safetensors`, each in a folder of its own: one of them a main
//! file's choice, three in the list under the choices.
//!
//! A main file's choice is named by its quantisation or precision when no other choice has
//! the same (`Q4_K_M`), else by its file's name ([`choice_names`]); a file in the list under
//! the choices by its file's name. The page is one list: a file shown under a name another
//! file on the page has, choice or not, says beside it what tells them apart
//! ([`tell_apart`]), the smallest thing that does: its quantisation or precision when each of
//! them has its own, else the end of its folder. A name no other file on the page has says
//! nothing more.
//!
//! A file's size is not one of the things said, though two files of one name often differ in
//! it: every choice and every row already shows its size beside its name, so saying it again
//! would add nothing, and two files of one name and one size would still need their folders.
//!
//! Task M1: installed models get the same help where they are listed (Get models' cards, the
//! model sheet, the downloads list and "from <model>" in Files): an installed model from a
//! search is named "<repository> (<quantisation>)", so two files of one repository can share a
//! name, and an imported file is named by its file's name. Nothing stored is renamed; each
//! installed model of a name another has says what tells it apart ([`tell_installed_apart`]).

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

/// What a file listed under a name another file in its list has says beside that name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Apart {
    /// Its quantisation or precision (`BF16`): each file of that name has its own.
    Format(String),
    /// The end of its folder in the repository, as short as tells the files of that name
    /// apart (`fp8`, `v2/unet`); empty for a file at the top of the repository.
    Folder(String),
}

/// One file as a list names it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Listed<'a> {
    /// The name the list shows for it.
    pub name: &'a str,
    /// Its quantisation or precision, when its path says one.
    pub format: Option<&'a str>,
    /// Its path in the repository.
    pub path: &'a str,
}

/// A file's name from its path in a repository.
pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The name each main file's choice shows, in order, from its path and its quantisation or
/// precision (empty for none): the quantisation or precision when no other choice has the
/// same, else its file's name.
pub(crate) fn choice_names(choices: &[(&str, &str)]) -> Vec<String> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, format) in choices {
        *count.entry(*format).or_default() += 1;
    }
    choices
        .iter()
        .map(|(path, format)| {
            if !format.is_empty() && count[format] == 1 {
                (*format).to_owned()
            } else {
                file_name(path).to_owned()
            }
        })
        .collect()
}

/// For each of `files`, in order: what it says beside its name, `None` when no other file of
/// the list has that name. The files of one name all say the same kind of thing: their
/// quantisation or precision when each has one and no two the same, else their folders.
pub(crate) fn tell_apart(files: &[Listed<'_>]) -> Vec<Option<Apart>> {
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, file) in files.iter().enumerate() {
        by_name.entry(file.name).or_default().push(i);
    }
    let mut out = vec![None; files.len()];
    for group in by_name.values().filter(|group| group.len() > 1) {
        let formats: Vec<&str> = group
            .iter()
            .filter_map(|&i| files[i].format.filter(|format| !format.is_empty()))
            .collect();
        let each_its_own = formats.len() == group.len() && all_differ(formats.iter().copied());
        if each_its_own {
            for (&i, format) in group.iter().zip(formats) {
                out[i] = Some(Apart::Format(format.to_owned()));
            }
            continue;
        }
        let paths: Vec<&str> = group.iter().map(|&i| files[i].path).collect();
        for (&i, folder) in group.iter().zip(folder_ends(&paths)) {
            out[i] = Some(Apart::Folder(folder));
        }
    }
    out
}

/// What an installed model whose name another installed model has says beside that name
/// ([`tell_installed_apart`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelApart {
    /// The end of its file's folder, in its repository or on this computer, as short as tells
    /// the models of that name apart (`turbo`); empty for a file at the top of a repository.
    Folder(String),
    /// Its file's name (`qwen-a-bf16.safetensors`), or the end of its path on this computer
    /// as long as tells them apart.
    File(String),
    /// The repository it is from (`someone/model`), or that and its file's path in it.
    From(String),
}

/// Where an installed model's model file is.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Place<'a> {
    /// A file of a Hugging Face repository: the repository (`owner/name`) and its path there.
    Hub { repo: &'a str, path: &'a str },
    /// A file on this computer: its path.
    Disk(&'a str),
}

/// One installed model as the lists name it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Installed<'a> {
    /// The name the lists show for it.
    pub name: &'a str,
    /// Where its model file is; `None` when its row does not say.
    pub place: Option<Place<'a>>,
}

/// For each of `models`, in order: what it says beside its name, `None` when no other
/// installed model has that name. Nothing stored is renamed (a name is in run records and the
/// AI label). Models of one name have one quantisation, which their name says already
/// (`<repository> (BF16)`), so the rule starts at the folder. Of the models of one name, those
/// of Hugging Face repositories say: one alone, its repository; several of one repository,
/// the end of their folders as short as tells them apart, else their files' names; several
/// repositories, each its own, their repositories; else where each is in full. Those from this
/// computer (an imported file is named by its file's name) say the end of their folders on
/// the disk, else the end of their paths. A model with no place, or the only one from this
/// computer, says nothing: the others of its name say what they are.
pub(crate) fn tell_installed_apart(models: &[Installed<'_>]) -> Vec<Option<ModelApart>> {
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, model) in models.iter().enumerate() {
        by_name.entry(model.name).or_default().push(i);
    }
    let mut out = vec![None; models.len()];
    for group in by_name.values().filter(|group| group.len() > 1) {
        let mut hub = Vec::new();
        let mut disk = Vec::new();
        for &i in group {
            match models[i].place {
                Some(Place::Hub { repo, path }) => hub.push((i, repo, path)),
                Some(Place::Disk(path)) => disk.push((i, path.replace('\\', "/"))),
                None => {}
            }
        }
        if !hub.is_empty() {
            let places: Vec<(&str, &str)> = hub.iter().map(|&(_, r, p)| (r, p)).collect();
            for ((i, ..), apart) in hub.iter().zip(hub_apart(&places)) {
                out[*i] = Some(apart);
            }
        }
        if disk.len() > 1 {
            let paths: Vec<&str> = disk.iter().map(|(_, p)| p.as_str()).collect();
            let folders = folder_ends(&paths);
            let said: Vec<ModelApart> = if all_differ(folders.iter().map(String::as_str)) {
                folders.into_iter().map(ModelApart::Folder).collect()
            } else {
                path_ends(&paths)
                    .into_iter()
                    .map(ModelApart::File)
                    .collect()
            };
            for ((i, _), apart) in disk.iter().zip(said) {
                out[*i] = Some(apart);
            }
        }
    }
    out
}

/// What each file of a Hugging Face repository says, of models of one name (all different).
fn hub_apart(places: &[(&str, &str)]) -> Vec<ModelApart> {
    let from = |(repo, _): &(&str, &str)| ModelApart::From((*repo).to_owned());
    if places.len() == 1 {
        return places.iter().map(from).collect();
    }
    let repos = || places.iter().map(|(repo, _)| *repo);
    let one_repo = repos().collect::<BTreeSet<_>>().len() == 1;
    if !one_repo && all_differ(repos()) {
        return places.iter().map(from).collect();
    }
    if one_repo {
        let paths: Vec<&str> = places.iter().map(|(_, path)| *path).collect();
        let folders = folder_ends(&paths);
        if all_differ(folders.iter().map(String::as_str)) {
            return folders.into_iter().map(ModelApart::Folder).collect();
        }
        let files: Vec<&str> = paths.iter().map(|path| file_name(path)).collect();
        if all_differ(files.iter().copied()) {
            return files
                .into_iter()
                .map(|f| ModelApart::File(f.to_owned()))
                .collect();
        }
    }
    places
        .iter()
        .map(|(repo, path)| ModelApart::From(format!("{repo}/{path}")))
        .collect()
}

/// The end of each path: its file's name, or more of the path before it until no two are the
/// same, at most the whole path.
fn path_ends(paths: &[&str]) -> Vec<String> {
    let parts: Vec<Vec<&str>> = paths.iter().map(|p| p.split('/').collect()).collect();
    let longest = parts.iter().map(Vec::len).max().unwrap_or(0);
    let ends = |n: usize| -> Vec<String> {
        parts
            .iter()
            .map(|p| p[p.len().saturating_sub(n)..].join("/"))
            .collect()
    };
    (1..=longest)
        .map(&ends)
        .find(|ends| all_differ(ends.iter().map(String::as_str)))
        .unwrap_or_else(|| ends(longest))
}

fn all_differ<'a>(items: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = BTreeSet::new();
    items.into_iter().all(|item| seen.insert(item))
}

/// The end of each path's folder: its last folder, or more of them until no two are the
/// same, at most the whole folder. A file at the top of the repository has none (empty).
fn folder_ends(paths: &[&str]) -> Vec<String> {
    let folders: Vec<Vec<&str>> = paths
        .iter()
        .map(|path| {
            let mut parts: Vec<&str> = path.split('/').collect();
            parts.pop();
            parts
        })
        .collect();
    let deepest = folders.iter().map(Vec::len).max().unwrap_or(0);
    let ends = |n: usize| -> Vec<String> {
        folders
            .iter()
            .map(|folder| folder[folder.len().saturating_sub(n)..].join("/"))
            .collect()
    };
    (1..=deepest)
        .map(&ends)
        .find(|ends| all_differ(ends.iter().map(String::as_str)))
        .unwrap_or_else(|| ends(deepest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed<'a>(name: &'a str, format: Option<&'a str>, path: &'a str) -> Listed<'a> {
        Listed { name, format, path }
    }

    fn folder(end: &str) -> Option<Apart> {
        Some(Apart::Folder(end.to_owned()))
    }

    #[test]
    fn a_choice_is_named_by_its_quantisation_when_no_other_has_it() {
        assert_eq!(
            choice_names(&[
                ("a/model-Q8_0.gguf", "Q8_0"),
                ("model-Q4_K_M.gguf", "Q4_K_M"),
                // Two of one precision, and two with none: their files' names.
                ("model-BF16.gguf", "BF16"),
                ("model-BF16/diffusion_pytorch_model.safetensors", "BF16"),
                ("model-FP8-comfy.safetensors", ""),
                ("512/model.safetensors", ""),
            ]),
            [
                "Q8_0",
                "Q4_K_M",
                "model-BF16.gguf",
                "diffusion_pytorch_model.safetensors",
                "model-FP8-comfy.safetensors",
                "model.safetensors",
            ]
        );
        assert!(choice_names(&[]).is_empty());
    }

    #[test]
    fn a_name_no_other_file_has_says_nothing_more() {
        let files = [
            listed("Q8_0", Some("Q8_0"), "model-Q8_0.gguf"),
            listed("model.safetensors", None, "model.safetensors"),
            listed("ae.safetensors", None, "vae/ae.safetensors"),
        ];
        assert_eq!(tell_apart(&files), [None, None, None]);
        assert!(tell_apart(&[]).is_empty());
    }

    /// The owner's page: three files of one name, in three folders (two of them the same
    /// size).
    #[test]
    fn files_of_one_name_say_their_folders() {
        let name = "diffusion_pytorch_model.safetensors";
        let files = [
            listed(
                name,
                None,
                "qwen-FP8-torchao/diffusion_pytorch_model.safetensors",
            ),
            listed(
                "qwen-NVFP4-comfy.safetensors",
                None,
                "qwen-NVFP4-comfy.safetensors",
            ),
            listed(
                name,
                None,
                "qwen-INT8-bnb/diffusion_pytorch_model.safetensors",
            ),
            listed(
                name,
                None,
                "qwen-NF4-bnb/diffusion_pytorch_model.safetensors",
            ),
        ];
        assert_eq!(
            tell_apart(&files),
            [
                folder("qwen-FP8-torchao"),
                None,
                folder("qwen-INT8-bnb"),
                folder("qwen-NF4-bnb")
            ]
        );
    }

    #[test]
    fn a_folder_is_as_short_as_tells_them_apart() {
        // The last folder is enough.
        let files = [
            listed("model.safetensors", None, "split/512/model.safetensors"),
            listed("model.safetensors", None, "split/1024/model.safetensors"),
        ];
        assert_eq!(tell_apart(&files), [folder("512"), folder("1024")]);
        // The same last folder: one more.
        let files = [
            listed("model.safetensors", None, "v1/unet/model.safetensors"),
            listed("model.safetensors", None, "v2/unet/model.safetensors"),
            listed("model.safetensors", None, "v2/other/model.safetensors"),
        ];
        assert_eq!(
            tell_apart(&files),
            [folder("v1/unet"), folder("v2/unet"), folder("v2/other")]
        );
        // One of them at the top of the repository: no folder to say.
        let files = [
            listed("model.safetensors", None, "model.safetensors"),
            listed("model.safetensors", None, "fp8/model.safetensors"),
        ];
        assert_eq!(tell_apart(&files), [folder(""), folder("fp8")]);
    }

    #[test]
    fn a_quantisation_of_its_own_is_said_before_a_folder() {
        // Each has its own: the quantisation or precision.
        let files = [
            listed("model.safetensors", Some("F16"), "F16/model.safetensors"),
            listed("model.safetensors", Some("BF16"), "BF16/model.safetensors"),
        ];
        assert_eq!(
            tell_apart(&files),
            [
                Some(Apart::Format("F16".into())),
                Some(Apart::Format("BF16".into()))
            ]
        );
        // Two the same, or one with none: the folders, for each of them.
        let files = [
            listed("model.gguf", Some("Q4_K_M"), "a/model.gguf"),
            listed("model.gguf", Some("Q4_K_M"), "b/model.gguf"),
            listed("model.gguf", Some("Q8_0"), "c/model.gguf"),
        ];
        assert_eq!(tell_apart(&files), [folder("a"), folder("b"), folder("c")]);
        let files = [
            listed("model.safetensors", Some("F16"), "F16/model.safetensors"),
            listed("model.safetensors", Some(""), "fp8/model.safetensors"),
            listed("model.safetensors", None, "int8/model.safetensors"),
        ];
        assert_eq!(
            tell_apart(&files),
            [folder("F16"), folder("fp8"), folder("int8")]
        );
    }

    fn hub<'a>(name: &'a str, repo: &'a str, path: &'a str) -> Installed<'a> {
        Installed {
            name,
            place: Some(Place::Hub { repo, path }),
        }
    }

    fn disk<'a>(name: &'a str, path: &'a str) -> Installed<'a> {
        Installed {
            name,
            place: Some(Place::Disk(path)),
        }
    }

    fn says(models: &[Installed<'_>]) -> Vec<Option<serde_json::Value>> {
        tell_installed_apart(models)
            .into_iter()
            .map(|a| a.map(|a| serde_json::to_value(a).unwrap()))
            .collect()
    }

    /// Task M1: two installed files of one repository got one name ("<repository> (BF16)");
    /// each says its folder in the repository, and a name no other model has says nothing.
    #[test]
    fn installed_models_of_one_name_say_their_folders() {
        let models = [
            hub("Qwen (BF16)", "q/Qwen", "turbo/qwen-bf16.safetensors"),
            hub("Flux", "b/Flux", "flux1-dev.safetensors"),
            hub("Qwen (BF16)", "q/Qwen", "base/qwen-bf16.safetensors"),
        ];
        assert_eq!(
            says(&models),
            [
                Some(serde_json::json!({"folder": "turbo"})),
                None,
                Some(serde_json::json!({"folder": "base"})),
            ]
        );
        assert!(tell_installed_apart(&[]).is_empty());
    }

    /// Two files from this computer of one name (an imported file is named by its file's
    /// name): the end of each one's folder on the disk, as short as tells them apart.
    #[test]
    fn files_from_this_computer_say_their_folders() {
        let models = [
            disk("model.safetensors", "/home/me/flux/model.safetensors"),
            disk("model.safetensors", "C:/Users/me/qwen/model.safetensors"),
            disk("other.gguf", "/home/me/flux/other.gguf"),
        ];
        assert_eq!(
            says(&models),
            [
                Some(serde_json::json!({"folder": "flux"})),
                Some(serde_json::json!({"folder": "qwen"})),
                None,
            ]
        );
    }

    /// The rest of the rule the lists followed before (`sameName.ts`): files of one folder by
    /// their file's name, models of several repositories by their repository, one model from a
    /// repository among others of its name by its repository, and where nothing else does,
    /// where each is in full. A model with no place says nothing.
    #[test]
    fn installed_models_say_their_file_or_repository_when_a_folder_does_not_tell() {
        let models = [
            hub("Qwen (BF16)", "q/Qwen", "qwen-a-bf16.safetensors"),
            hub("Qwen (BF16)", "q/Qwen", "qwen-b-bf16.safetensors"),
        ];
        assert_eq!(
            says(&models),
            [
                Some(serde_json::json!({"file": "qwen-a-bf16.safetensors"})),
                Some(serde_json::json!({"file": "qwen-b-bf16.safetensors"})),
            ]
        );
        let models = [
            hub("Flux", "alice/Flux", "flux.gguf"),
            hub("Flux", "bob/Flux", "flux.gguf"),
        ];
        assert_eq!(
            says(&models),
            [
                Some(serde_json::json!({"from": "alice/Flux"})),
                Some(serde_json::json!({"from": "bob/Flux"})),
            ]
        );
        // One of a repository beside a file from this computer and one with no place.
        let models = [
            hub("model.gguf", "alice/m", "model.gguf"),
            disk("model.gguf", "/home/me/model.gguf"),
            Installed {
                name: "model.gguf",
                place: None,
            },
        ];
        assert_eq!(
            says(&models),
            [Some(serde_json::json!({"from": "alice/m"})), None, None]
        );
        // Two repositories, one of them twice: where each is in full.
        let models = [
            hub("M", "a/M", "x/m.gguf"),
            hub("M", "a/M", "y/m.gguf"),
            hub("M", "b/M", "m.gguf"),
        ];
        assert_eq!(
            says(&models),
            [
                Some(serde_json::json!({"from": "a/M/x/m.gguf"})),
                Some(serde_json::json!({"from": "a/M/y/m.gguf"})),
                Some(serde_json::json!({"from": "b/M/m.gguf"})),
            ]
        );
    }

    #[test]
    fn what_tells_apart_goes_to_the_webview_by_its_kind() {
        assert_eq!(
            serde_json::to_value(Apart::Format("BF16".into())).unwrap(),
            serde_json::json!({"format": "BF16"})
        );
        assert_eq!(
            serde_json::to_value(Apart::Folder("v2/unet".into())).unwrap(),
            serde_json::json!({"folder": "v2/unet"})
        );
    }
}
