---
name: sdd-bug-assess
description: "Evaluar un informe de bug (speckit-bug-assess con opus)"
argument-hint: "Descripción o URL del bug (slug=... opcional)"
model: opus
disable-model-invocation: true
---

Lee `.claude/skills/speckit-bug-assess/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-bug-assess`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
