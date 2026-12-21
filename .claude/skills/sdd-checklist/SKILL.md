---
name: sdd-checklist
description: "Generar una checklist (speckit-checklist con sonnet)"
argument-hint: "Dominio de la checklist"
model: sonnet
context: fork
background: false
disable-model-invocation: true
---

Lee `.claude/skills/speckit-checklist/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-checklist`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
