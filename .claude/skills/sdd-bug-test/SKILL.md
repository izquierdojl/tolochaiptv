---
name: sdd-bug-test
description: "Verificar la corrección de un bug (speckit-bug-test con sonnet)"
argument-hint: "slug=<bug> (opcional)"
model: sonnet
context: fork
background: false
disable-model-invocation: true
---

Lee `.claude/skills/speckit-bug-test/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-bug-test`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
