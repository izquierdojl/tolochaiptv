---
name: sdd-specify
description: "Especificar una funcionalidad (speckit-specify con opus)"
argument-hint: "Describe la funcionalidad"
model: opus
disable-model-invocation: true
---

Lee `.claude/skills/speckit-specify/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-specify`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
