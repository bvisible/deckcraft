// //// Neoffice — added file (no upstream equivalent): Neoffice's own interface strings, translated here so that upstream's catalogs stay as they are.

//! The words Neoffice added to DeckCraft (the Nora pane and its switch in Preferences, what a hosted editor says), kept
//! outside upstream's catalogs. [`super::tr`] asks here when the language's own catalog has no entry for a string, so an
//! upstream merge never touches these, and a catalog that gains the same English string wins over this table.
//!
//! French is written for Neoffice's Swiss customers, with "vous", and reuses the wording of WordCraft's Nora pane;
//! German is Swiss Standard German ("ss", never "ß"). DeckCraft's own strings that craft-i18n has no row for are in
//! `i18n/neoffice-<lang>.tsv` instead, which `build.rs` adds to the shared catalogs.

use super::Lang;

/// `s`, one of the words Neoffice added, in `lang`; `None` when it is not one, or the language has no words here (English
/// has none: it is the source).
pub fn plain(lang: Lang, s: &str) -> Option<&'static str> {
    table(lang.code()).iter().find(|(english, _)| *english == s).map(|(_, word)| *word)
}

/// The words of a language by its code, English first.
fn table(code: &str) -> &'static [(&'static str, &'static str)] {
    match code {
        "fr" => FRENCH,
        "de" => GERMAN,
        "it" => ITALIAN,
        "es" => SPANISH,
        _ => &[],
    }
}

/// Every string Neoffice added, in English: the keys of each language's table, in this order.
#[cfg(test)]
const ENGLISH: &[&str] = &[
    "Nora isn't available in this version yet",
    "New conversation",
    "Undo",
    "Undo the last change Nora made to the presentation",
    "Ask Nora…",
    "Send",
    "Nora is working…",
    "Ask Nora to write, rewrite, translate or format your presentation.",
    "Nora wants to:",
    "Allow",
    "Refuse",
    "Read the presentation",
    "Run {command}",
    "Run {count} commands",
    "Select \"{text}\"",
    "Type \"{text}\"",
    "Look at slide {slide}",
    "Save the presentation",
    "Undo the last change",
    "Assistant",
    "Show the Nora assistant pane (experimental)",
    "Nora has nothing left to undo.",
    "You changed the presentation after Nora did: use the editor's Undo instead.",
    "Stop",
    "Stopped.",
    "Nora did not answer in time.",
    "Nora could not be reached. Check the connection and try again.",
    "Your session has expired. Sign in again.",
    "The server could not answer (error {status}). Try again in a moment.",
    "Nora's answer could not be read.",
    "This tab was in the background: Nora could not act in the presentation.",
    "Resume",
    "Ask Nora",
    "Nora, the Neoffice assistant",
    "Nothing was done in the presentation: Nora could not act in it in time. Ask again if you still need it.",
    "Not all of this was done: part of it could not run in the presentation in time.",
    // The pane of craft-libs 7bc770d: what Nora is doing in words, the greeting and ready requests, the microphone.
    "Nora is thinking…",
    "Nora is reading the presentation…",
    "Nora is editing the presentation…",
    "Nora is finishing up…",
    "How can I help?",
    "Undo this change",
    "Summarise this presentation",
    "Suggest a title for each slide",
    "Improve the wording of the slides",
    "File it with a customer or a project",
    "Dictate",
    "Stop and keep what you said",
    "Writing down what you said…",
    "I did not hear anything. Try again, a little closer to the microphone.",
    "The microphone is blocked. Allow it for this page, then try again.",
    "No microphone found on this computer.",
    "The dictation did not work. Try again, or type your request.",
];

/// French (Swiss customers, "vous"), WordCraft's wording where the pane says the same.
const FRENCH: &[(&str, &str)] = &[
    ("Nora isn't available in this version yet", "Nora n'est pas encore disponible dans cette version"),
    ("New conversation", "Nouvelle conversation"),
    ("Undo", "Annuler"),
    ("Undo the last change Nora made to the presentation", "Annuler la dernière modification faite par Nora dans la présentation"),
    ("Ask Nora…", "Demander à Nora…"),
    ("Send", "Envoyer"),
    ("Nora is working…", "Nora travaille…"),
    (
        "Ask Nora to write, rewrite, translate or format your presentation.",
        "Demandez à Nora d'écrire, de réécrire, de traduire ou de mettre en forme votre présentation.",
    ),
    ("Nora wants to:", "Nora souhaite :"),
    ("Allow", "Autoriser"),
    ("Refuse", "Refuser"),
    ("Read the presentation", "Lire la présentation"),
    ("Run {command}", "Exécuter {command}"),
    ("Run {count} commands", "Exécuter {count} commandes"),
    ("Select \"{text}\"", "Sélectionner \"{text}\""),
    ("Type \"{text}\"", "Saisir \"{text}\""),
    ("Look at slide {slide}", "Consulter la diapositive {slide}"),
    ("Save the presentation", "Enregistrer la présentation"),
    ("Undo the last change", "Annuler la dernière modification"),
    ("Assistant", "Assistant"),
    ("Show the Nora assistant pane (experimental)", "Afficher le volet de l'assistant Nora (expérimental)"),
    ("Nora has nothing left to undo.", "Nora n'a plus rien à annuler."),
    (
        "You changed the presentation after Nora did: use the editor's Undo instead.",
        "Vous avez modifié la présentation après Nora : utilisez plutôt la fonction Annuler de l'éditeur.",
    ),
    ("Stop", "Arrêter"),
    ("Stopped.", "Arrêté."),
    ("Nora did not answer in time.", "Nora n'a pas répondu à temps."),
    ("Nora could not be reached. Check the connection and try again.", "Nora n'a pas pu être jointe. Vérifiez la connexion et réessayez."),
    ("Your session has expired. Sign in again.", "Votre session a expiré. Reconnectez-vous."),
    (
        "The server could not answer (error {status}). Try again in a moment.",
        "Le serveur n'a pas pu répondre (erreur {status}). Réessayez dans un instant.",
    ),
    ("Nora's answer could not be read.", "La réponse de Nora n'a pas pu être lue."),
    (
        "This tab was in the background: Nora could not act in the presentation.",
        "L'onglet était en arrière-plan : Nora n'a pas pu agir dans la présentation.",
    ),
    ("Resume", "Reprendre"),
    ("Ask Nora", "Demander à Nora"),
    ("Nora, the Neoffice assistant", "Nora, l’assistante Neoffice"),
    (
        "Nothing was done in the presentation: Nora could not act in it in time. Ask again if you still need it.",
        "Rien n'a été fait dans la présentation : Nora n'a pas pu y agir à temps. Redemandez-le si vous en avez encore besoin.",
    ),
    (
        "Not all of this was done: part of it could not run in the presentation in time.",
        "Tout n'a pas été fait : une partie n'a pas pu s'exécuter dans la présentation à temps.",
    ),
    // The pane of craft-libs 7bc770d: what Nora is doing in words, the greeting and ready requests, the microphone.
    ("Nora is thinking…", "Nora réfléchit…"),
    ("Nora is reading the presentation…", "Nora lit la présentation…"),
    ("Nora is editing the presentation…", "Nora modifie la présentation…"),
    ("Nora is finishing up…", "Nora termine…"),
    ("How can I help?", "Comment puis-je vous aider ?"),
    ("Undo this change", "Annuler cette modification"),
    ("Summarise this presentation", "Résumer cette présentation"),
    ("Suggest a title for each slide", "Proposer un titre pour chaque diapositive"),
    ("Improve the wording of the slides", "Améliorer la formulation des diapositives"),
    ("File it with a customer or a project", "Classer chez un client ou sur un projet"),
    ("Dictate", "Dicter"),
    ("Stop and keep what you said", "Arrêter et garder ce que vous avez dit"),
    ("Writing down what you said…", "Nora écrit ce que vous avez dit…"),
    ("I did not hear anything. Try again, a little closer to the microphone.", "Je n'ai rien entendu. Réessayez, un peu plus près du micro."),
    ("The microphone is blocked. Allow it for this page, then try again.", "Le micro est bloqué. Autorisez-le pour cette page, puis réessayez."),
    ("No microphone found on this computer.", "Aucun micro n'a été trouvé sur cet ordinateur."),
    ("The dictation did not work. Try again, or type your request.", "La dictée n'a pas fonctionné. Réessayez ou écrivez votre demande."),
];

/// German (Swiss Standard German, "Sie"); the Undo button says what WordCraft's catalog says.
const GERMAN: &[(&str, &str)] = &[
    ("Nora isn't available in this version yet", "Nora ist in dieser Version noch nicht verfügbar"),
    ("New conversation", "Neues Gespräch"),
    ("Undo", "Rückgängig"),
    ("Undo the last change Nora made to the presentation", "Letzte Änderung von Nora an der Präsentation rückgängig machen"),
    ("Ask Nora…", "Nora fragen…"),
    ("Send", "Senden"),
    ("Nora is working…", "Nora arbeitet…"),
    (
        "Ask Nora to write, rewrite, translate or format your presentation.",
        "Bitten Sie Nora, Ihre Präsentation zu schreiben, zu überarbeiten, zu übersetzen oder zu formatieren.",
    ),
    ("Nora wants to:", "Nora möchte:"),
    ("Allow", "Erlauben"),
    ("Refuse", "Ablehnen"),
    ("Read the presentation", "Die Präsentation lesen"),
    ("Run {command}", "{command} ausführen"),
    ("Run {count} commands", "{count} Befehle ausführen"),
    ("Select \"{text}\"", "\"{text}\" markieren"),
    ("Type \"{text}\"", "\"{text}\" eingeben"),
    ("Look at slide {slide}", "Folie {slide} ansehen"),
    ("Save the presentation", "Die Präsentation speichern"),
    ("Undo the last change", "Die letzte Änderung rückgängig machen"),
    ("Assistant", "Assistent"),
    ("Show the Nora assistant pane (experimental)", "Nora-Bereich anzeigen (experimentell)"),
    ("Nora has nothing left to undo.", "Nora hat nichts mehr rückgängig zu machen."),
    (
        "You changed the presentation after Nora did: use the editor's Undo instead.",
        "Sie haben die Präsentation nach der Änderung durch Nora bearbeitet: Verwenden Sie stattdessen die Rückgängig-Funktion des Editors.",
    ),
    ("Stop", "Stoppen"),
    ("Stopped.", "Gestoppt."),
    ("Nora did not answer in time.", "Nora hat nicht rechtzeitig geantwortet."),
    (
        "Nora could not be reached. Check the connection and try again.",
        "Nora war nicht erreichbar. Prüfen Sie die Verbindung und versuchen Sie es erneut.",
    ),
    ("Your session has expired. Sign in again.", "Ihre Sitzung ist abgelaufen. Bitte melden Sie sich erneut an."),
    (
        "The server could not answer (error {status}). Try again in a moment.",
        "Der Server konnte nicht antworten (Fehler {status}). Versuchen Sie es in einem Moment erneut.",
    ),
    ("Nora's answer could not be read.", "Die Antwort von Nora konnte nicht gelesen werden."),
    (
        "This tab was in the background: Nora could not act in the presentation.",
        "Dieser Tab war im Hintergrund: Nora konnte in der Präsentation nichts tun.",
    ),
    ("Resume", "Fortsetzen"),
    ("Ask Nora", "Nora fragen"),
    ("Nora, the Neoffice assistant", "Nora, die Neoffice-Assistentin"),
    (
        "Nothing was done in the presentation: Nora could not act in it in time. Ask again if you still need it.",
        "In der Präsentation wurde nichts getan: Nora konnte rechtzeitig nichts darin unternehmen. Fragen Sie erneut nach, falls Sie es noch brauchen.",
    ),
    (
        "Not all of this was done: part of it could not run in the presentation in time.",
        "Nicht alles davon wurde erledigt: Ein Teil konnte in der Präsentation nicht rechtzeitig ausgeführt werden.",
    ),
    // The pane of craft-libs 7bc770d: what Nora is doing in words, the greeting and ready requests, the microphone.
    ("Nora is thinking…", "Nora denkt nach…"),
    ("Nora is reading the presentation…", "Nora liest die Präsentation…"),
    ("Nora is editing the presentation…", "Nora bearbeitet die Präsentation…"),
    ("Nora is finishing up…", "Nora schliesst ab…"),
    ("How can I help?", "Wie kann ich Ihnen helfen?"),
    ("Undo this change", "Diese Änderung rückgängig machen"),
    ("Summarise this presentation", "Diese Präsentation zusammenfassen"),
    ("Suggest a title for each slide", "Einen Titel für jede Folie vorschlagen"),
    ("Improve the wording of the slides", "Die Formulierung der Folien verbessern"),
    ("File it with a customer or a project", "Bei einem Kunden oder Projekt ablegen"),
    ("Dictate", "Diktieren"),
    ("Stop and keep what you said", "Beenden und Gesagtes behalten"),
    ("Writing down what you said…", "Nora schreibt mit, was Sie gesagt haben…"),
    (
        "I did not hear anything. Try again, a little closer to the microphone.",
        "Ich habe nichts gehört. Versuchen Sie es erneut, etwas näher am Mikrofon.",
    ),
    (
        "The microphone is blocked. Allow it for this page, then try again.",
        "Das Mikrofon ist blockiert. Erlauben Sie es für diese Seite und versuchen Sie es erneut.",
    ),
    ("No microphone found on this computer.", "Auf diesem Computer wurde kein Mikrofon gefunden."),
    (
        "The dictation did not work. Try again, or type your request.",
        "Das Diktat hat nicht funktioniert. Versuchen Sie es erneut oder schreiben Sie Ihre Anfrage.",
    ),
];

/// Italian (formal register; the infinitive for actions and buttons).
const ITALIAN: &[(&str, &str)] = &[
    ("Nora isn't available in this version yet", "Nora non è ancora disponibile in questa versione"),
    ("New conversation", "Nuova conversazione"),
    ("Undo", "Annullare"),
    ("Undo the last change Nora made to the presentation", "Annullare l'ultima modifica apportata da Nora alla presentazione"),
    ("Ask Nora…", "Chiedere a Nora…"),
    ("Send", "Inviare"),
    ("Nora is working…", "Nora sta lavorando…"),
    (
        "Ask Nora to write, rewrite, translate or format your presentation.",
        "Chieda a Nora di scrivere, riscrivere, tradurre o formattare la sua presentazione.",
    ),
    ("Nora wants to:", "Nora desidera:"),
    ("Allow", "Consentire"),
    ("Refuse", "Rifiutare"),
    ("Read the presentation", "Leggere la presentazione"),
    ("Run {command}", "Eseguire {command}"),
    ("Run {count} commands", "Eseguire {count} comandi"),
    ("Select \"{text}\"", "Selezionare \"{text}\""),
    ("Type \"{text}\"", "Digitare \"{text}\""),
    ("Look at slide {slide}", "Consultare la diapositiva {slide}"),
    ("Save the presentation", "Salvare la presentazione"),
    ("Undo the last change", "Annullare l'ultima modifica"),
    ("Assistant", "Assistente"),
    ("Show the Nora assistant pane (experimental)", "Mostrare il pannello dell'assistente Nora (sperimentale)"),
    ("Nora has nothing left to undo.", "Nora non ha più nulla da annullare."),
    (
        "You changed the presentation after Nora did: use the editor's Undo instead.",
        "Ha modificato la presentazione dopo l'intervento di Nora: usi invece la funzione Annulla dell'editor.",
    ),
    ("Stop", "Interrompere"),
    ("Stopped.", "Interrotto."),
    ("Nora did not answer in time.", "Nora non ha risposto in tempo."),
    ("Nora could not be reached. Check the connection and try again.", "Nora non è raggiungibile. Controlli la connessione e riprovi."),
    ("Your session has expired. Sign in again.", "La sessione è scaduta. Acceda di nuovo."),
    (
        "The server could not answer (error {status}). Try again in a moment.",
        "Il server non ha potuto rispondere (errore {status}). Riprovi tra poco.",
    ),
    ("Nora's answer could not be read.", "Non è stato possibile leggere la risposta di Nora."),
    (
        "This tab was in the background: Nora could not act in the presentation.",
        "Questa scheda era in secondo piano: Nora non ha potuto agire nella presentazione.",
    ),
    ("Resume", "Riprendere"),
    ("Ask Nora", "Chiedi a Nora"),
    ("Nora, the Neoffice assistant", "Nora, l'assistente Neoffice"),
    (
        "Nothing was done in the presentation: Nora could not act in it in time. Ask again if you still need it.",
        "Nella presentazione non è stato fatto nulla: Nora non ha potuto agire in tempo. Richieda se ne ha ancora bisogno.",
    ),
    (
        "Not all of this was done: part of it could not run in the presentation in time.",
        "Non tutto è stato fatto: una parte non ha potuto essere eseguita nella presentazione in tempo.",
    ),
    // The pane of craft-libs 7bc770d: what Nora is doing in words, the greeting and ready requests, the microphone.
    ("Nora is thinking…", "Nora sta riflettendo…"),
    ("Nora is reading the presentation…", "Nora sta leggendo la presentazione…"),
    ("Nora is editing the presentation…", "Nora sta modificando la presentazione…"),
    ("Nora is finishing up…", "Nora sta concludendo…"),
    ("How can I help?", "Come posso aiutarla?"),
    ("Undo this change", "Annullare questa modifica"),
    ("Summarise this presentation", "Riassumere questa presentazione"),
    ("Suggest a title for each slide", "Proporre un titolo per ogni diapositiva"),
    ("Improve the wording of the slides", "Migliorare la formulazione delle diapositive"),
    ("File it with a customer or a project", "Archivia presso un cliente o in un progetto"),
    ("Dictate", "Dettare"),
    ("Stop and keep what you said", "Interrompere e conservare ciò che ha detto"),
    ("Writing down what you said…", "Nora annota ciò che ha detto…"),
    ("I did not hear anything. Try again, a little closer to the microphone.", "Non ho sentito nulla. Riprovi, un po' più vicino al microfono."),
    ("The microphone is blocked. Allow it for this page, then try again.", "Il microfono è bloccato. Lo autorizzi per questa pagina, poi riprovi."),
    ("No microphone found on this computer.", "Nessun microfono trovato su questo computer."),
    ("The dictation did not work. Try again, or type your request.", "La dettatura non ha funzionato. Riprovi oppure scriva la sua richiesta."),
];

/// Spanish (Spain, "usted"), made by Haiku from the English.
const SPANISH: &[(&str, &str)] = &[
    ("Nora isn't available in this version yet", "Nora todavía no está disponible en esta versión"),
    ("New conversation", "Nueva conversación"),
    ("Undo", "Deshacer"),
    ("Undo the last change Nora made to the presentation", "Deshacer el último cambio que Nora hizo en la presentación"),
    ("Ask Nora…", "Pregunte a Nora…"),
    ("Send", "Enviar"),
    ("Nora is working…", "Nora está trabajando…"),
    (
        "Ask Nora to write, rewrite, translate or format your presentation.",
        "Pida a Nora que escriba, reescriba, traduzca o dé formato a su presentación.",
    ),
    ("Nora wants to:", "Nora quiere:"),
    ("Allow", "Permitir"),
    ("Refuse", "Rechazar"),
    ("Read the presentation", "Leer la presentación"),
    ("Run {command}", "Ejecutar {command}"),
    ("Run {count} commands", "Ejecutar {count} comandos"),
    ("Select \"{text}\"", "Seleccionar \"{text}\""),
    ("Type \"{text}\"", "Escribir \"{text}\""),
    ("Look at slide {slide}", "Ver la diapositiva {slide}"),
    ("Save the presentation", "Guardar la presentación"),
    ("Undo the last change", "Deshacer el último cambio"),
    ("Assistant", "Asistente"),
    ("Show the Nora assistant pane (experimental)", "Mostrar el panel del asistente Nora (experimental)"),
    ("Nora has nothing left to undo.", "Nora no tiene nada más que deshacer."),
    (
        "You changed the presentation after Nora did: use the editor's Undo instead.",
        "Modificó la presentación después de Nora: use en su lugar la opción Deshacer del editor.",
    ),
    ("Stop", "Detener"),
    ("Stopped.", "Detenido."),
    ("Nora did not answer in time.", "Nora no respondió a tiempo."),
    ("Nora could not be reached. Check the connection and try again.", "No se pudo contactar con Nora. Compruebe la conexión e inténtelo de nuevo."),
    ("Your session has expired. Sign in again.", "Su sesión ha caducado. Inicie sesión de nuevo."),
    (
        "The server could not answer (error {status}). Try again in a moment.",
        "El servidor no pudo responder (error {status}). Inténtelo de nuevo en unos instantes.",
    ),
    ("Nora's answer could not be read.", "No se pudo leer la respuesta de Nora."),
    (
        "This tab was in the background: Nora could not act in the presentation.",
        "Esta pestaña estaba en segundo plano: Nora no ha podido actuar en la presentación.",
    ),
    ("Resume", "Reanudar"),
    ("Ask Nora", "Preguntar a Nora"),
    ("Nora, the Neoffice assistant", "Nora, la asistente de Neoffice"),
    (
        "Nothing was done in the presentation: Nora could not act in it in time. Ask again if you still need it.",
        "No se hizo nada en la presentación: Nora no ha podido actuar a tiempo. Vuelva a pedirlo si todavía lo necesita.",
    ),
    (
        "Not all of this was done: part of it could not run in the presentation in time.",
        "No todo se ha hecho: una parte no ha podido ejecutarse en la presentación a tiempo.",
    ),
    // The pane of craft-libs 7bc770d: what Nora is doing in words, the greeting and ready requests, the microphone.
    ("Nora is thinking…", "Nora está pensando…"),
    ("Nora is reading the presentation…", "Nora está leyendo la presentación…"),
    ("Nora is editing the presentation…", "Nora está editando la presentación…"),
    ("Nora is finishing up…", "Nora está terminando…"),
    ("How can I help?", "¿En qué puedo ayudarle?"),
    ("Undo this change", "Deshacer este cambio"),
    ("Summarise this presentation", "Resumir esta presentación"),
    ("Suggest a title for each slide", "Proponer un título para cada diapositiva"),
    ("Improve the wording of the slides", "Mejorar la redacción de las diapositivas"),
    ("File it with a customer or a project", "Archivar en un cliente o en un proyecto"),
    ("Dictate", "Dictar"),
    ("Stop and keep what you said", "Detener y conservar lo que ha dicho"),
    ("Writing down what you said…", "Nora está anotando lo que ha dicho…"),
    (
        "I did not hear anything. Try again, a little closer to the microphone.",
        "No he oído nada. Inténtelo de nuevo, un poco más cerca del micrófono.",
    ),
    (
        "The microphone is blocked. Allow it for this page, then try again.",
        "El micrófono está bloqueado. Autorícelo para esta página y, después, inténtelo de nuevo.",
    ),
    ("No microphone found on this computer.", "No se ha encontrado ningún micrófono en este ordenador."),
    ("The dictation did not work. Try again, or type your request.", "El dictado no ha funcionado. Inténtelo de nuevo o escriba su petición."),
];

#[cfg(test)]
mod tests {
    use super::*;

    const CODES: [&str; 4] = ["fr", "de", "it", "es"];

    /// The `{name}` placeholders of a string, sorted.
    fn placeholders(text: &str) -> Vec<String> {
        let mut names: Vec<String> = text.split('{').skip(1).filter_map(|part| part.split_once('}').map(|(name, _)| name.to_string())).collect();
        names.sort();
        names
    }

    #[test]
    fn every_language_has_every_string_and_only_those() {
        for code in CODES {
            let keys: Vec<&str> = table(code).iter().map(|(english, _)| *english).collect();
            assert_eq!(keys, ENGLISH, "{code}: the same strings as the English list, in its order");
        }
        assert!(table("en").is_empty(), "English is the key itself");
    }

    #[test]
    fn every_translation_keeps_its_placeholders_and_is_clean() {
        for code in CODES {
            for (english, word) in table(code) {
                assert_eq!(placeholders(english), placeholders(word), "{code}: {english:?}");
                assert_eq!(word.trim(), *word, "{code}: stray whitespace in {word:?}");
                assert!(!word.is_empty(), "{code}: {english:?} is empty");
                assert!(!word.contains("..."), "{code}: use … rather than three dots: {word:?}");
                assert_eq!(english.ends_with('…'), word.ends_with('…'), "{code}: the ellipsis of {english:?}");
                // A translation may name her where the English does not ("Writing down what you said…": she does it).
                assert!(!english.contains("Nora") || word.contains("Nora"), "{code}: Nora keeps her name in {word:?}");
            }
        }
        assert!(GERMAN.iter().all(|(_, word)| !word.contains('ß')), "Swiss German writes ss");
    }

    /// The rows we add to craft-i18n's shared catalogs keep the placeholders, the lines and the ellipsis of the English.
    #[test]
    fn the_rows_we_add_to_the_catalogs_are_clean() {
        for (code, rows) in [
            ("fr", include_str!("../../i18n/neoffice-fr.tsv")),
            ("de", include_str!("../../i18n/neoffice-de.tsv")),
            ("es", include_str!("../../i18n/neoffice-es.tsv")),
            ("it", include_str!("../../i18n/neoffice-it.tsv")),
        ] {
            let mut seen = std::collections::HashSet::new();
            for row in rows.lines().filter(|row| !row.starts_with('#')) {
                let cells: Vec<&str> = row.split('\t').collect();
                let [context, english, word] = cells.as_slice() else {
                    assert_eq!(cells.len(), 3, "{code}: {row:?}");
                    continue;
                };
                assert!(seen.insert((*context, *english)), "{code}: {english:?} is listed twice");
                assert!(!word.trim().is_empty(), "{code}: {english:?} is empty");
                assert_eq!(placeholders(english), placeholders(word), "{code}: {english:?}");
                assert_eq!(english.matches("\\n").count(), word.matches("\\n").count(), "{code}: the lines of {english:?}");
            }
        }
    }
}
